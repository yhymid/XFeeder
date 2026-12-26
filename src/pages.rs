//! Pages whose feed follows from their own address (`Settings.FindFeeds`):
//! a package, a game, a tag.
//!
//! These sites do not say on the page where its feed is, name another one
//! there (PyPI: the new versions of every package), or refuse the page and
//! answer for the feed (Kickstarter, Royal Road, Stack Overflow, crates.io).
//! So the page is never asked for. Every feed here answered XFeeder on
//! 2026-12-23, and no site's `robots.txt` shuts it out.
use std::sync::LazyLock;

use regex::Regex;
use url::Url;

/// Sites of the Pepper network, and what a group is called there.
const PEPPER: [(&str, &str); 7] = [
    ("pepper.pl", "grupa"),
    ("mydealz.de", "gruppe"),
    ("preisjaeger.at", "gruppe"),
    ("dealabs.com", "groupe"),
    ("hotukdeals.com", "tag"),
    ("chollometro.com", "categorias"),
    ("nl.pepper.com", "groep"),
];

/// Whether an address is one of a Pepper site.
pub fn is_pepper(url: &str) -> bool {
    let site = Url::parse(url).ok();
    let site = site.as_ref().and_then(Url::host_str).unwrap_or("");
    let site = site.trim_start_matches("www.");
    PEPPER.iter().any(|(known, _)| *known == site)
}

/// Sites of the Stack Exchange network with a name of their own.
const STACKS: [&str; 6] = [
    "stackoverflow.com",
    "serverfault.com",
    "superuser.com",
    "askubuntu.com",
    "mathoverflow.net",
    "stackapps.com",
];

/// First parts of Letterboxd addresses that are not a member's name.
const LETTERBOXD: [&str; 16] = [
    "about",
    "activity",
    "apps",
    "contact",
    "crew",
    "film",
    "films",
    "invitations",
    "journal",
    "legal",
    "lists",
    "members",
    "pro",
    "search",
    "settings",
    "welcome",
];

/// First parts of Modrinth addresses that a project follows.
const MODRINTH: [&str; 7] = [
    "mod",
    "plugin",
    "modpack",
    "shader",
    "resourcepack",
    "datapack",
    "project",
];

/// Pages of Hugging Face that are not an account.
const HUGGING_FACE: [&str; 20] = [
    "api",
    "blog",
    "chat",
    "collections",
    "datasets",
    "docs",
    "enterprise",
    "inference",
    "join",
    "languages",
    "learn",
    "login",
    "metrics",
    "models",
    "organizations",
    "papers",
    "posts",
    "pricing",
    "spaces",
    "tasks",
];

fn number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// GitLab, on whatever site it runs (GNOME, KDE, Debian, gitlab.com): only its
/// addresses have a "-" between the project and the page.
fn gitlab(parts: &[&str]) -> Option<String> {
    let at = parts.iter().position(|part| *part == "-")?;
    let feed = match &parts[at + 1..] {
        ["releases", ..] => "releases.atom".to_string(),
        ["tags"] => "tags?format=atom".to_string(),
        ["commits", branch @ ..] if !branch.is_empty() => {
            format!("commits/{}?format=atom", branch.join("/"))
        }
        ["issues"] => "issues.atom?state=opened".to_string(),
        _ => return None,
    };
    (at >= 2).then(|| format!("{}/-/{feed}", parts[..at].join("/")))
}

/// The feed of the page at `page`, when its address tells it.
pub fn feed_url(page: &str) -> Option<String> {
    let url = Url::parse(page).ok()?;
    // `#sales` at the end of a store page asks for something else.
    if !matches!(url.scheme(), "http" | "https") || url.fragment().is_some() {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let site = host.strip_prefix("www.").unwrap_or(&host);
    let parts: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let query = |name: &str| {
        let mut pairs = url.query_pairs();
        pairs.find(|(key, _)| key == name).map(|(_, value)| value)
    };
    if let Some(feed) = gitlab(&parts).filter(|_| query("format").is_none()) {
        return Some(format!("https://{host}/{feed}"));
    }
    let feed = match (site, parts.as_slice()) {
        ("pypi.org", ["project", name, ..]) => {
            format!("https://pypi.org/rss/project/{name}/releases.xml")
        }
        ("crates.io", ["crates", name, ..]) => {
            format!("https://static.crates.io/rss/crates/{name}.xml")
        }
        ("rubygems.org", ["gems", name, ..]) => {
            format!("https://rubygems.org/gems/{name}/versions.atom")
        }
        ("nuget.org", ["packages", name, ..]) => {
            format!("https://www.nuget.org/packages/{name}/atom.xml")
        }
        ("packagist.org", ["packages", vendor, name]) => {
            format!("https://packagist.org/feeds/package.{vendor}/{name}.rss")
        }
        // Registries without a feed (`registries.rs`).
        ("flathub.org", ["apps", id] | [_, "apps", id]) if id.contains('.') => {
            format!("https://flathub.org/api/v2/appstream/{id}")
        }
        ("aur.archlinux.org", ["packages", name]) => {
            format!("https://aur.archlinux.org/rpc/v5/info/{name}")
        }
        ("archlinux.org", ["packages", repo, arch, name]) => {
            format!("https://archlinux.org/packages/{repo}/{arch}/{name}/json/")
        }
        ("npmjs.com", ["package", scope, name, ..]) if scope.starts_with('@') => {
            format!("https://registry.npmjs.org/-/package/{scope}%2F{name}/dist-tags")
        }
        ("npmjs.com", ["package", name, ..]) => {
            format!("https://registry.npmjs.org/-/package/{name}/dist-tags")
        }
        ("addons.mozilla.org", [.., "addon", name] | [.., "addon", name, "versions"]) => {
            format!("https://addons.mozilla.org/api/v5/addons/addon/{name}/")
        }
        ("apps.apple.com", [country, "app", .., id]) => format!(
            "https://itunes.apple.com/lookup?id={}&country={country}",
            id.strip_prefix("id").filter(|id| number(id))?
        ),
        ("galaxystore.samsung.com", ["detail", id]) => {
            format!("https://galaxystore.samsung.com/api/detail/{id}")
        }
        ("chromiumdash.appspot.com", ["releases"]) => {
            let asked = ["platform", "channel"]
                .map(|name| query(name).map_or(String::new(), |value| format!("{name}={value}&")));
            format!(
                "https://chromiumdash.appspot.com/fetch_releases?{}num=3",
                asked.concat()
            )
        }
        ("open-vsx.org", ["extension", owner, name, ..]) => {
            format!("https://open-vsx.org/api/{owner}/{name}")
        }
        ("modrinth.com", [kind, name, ..]) if MODRINTH.contains(kind) => {
            format!("https://api.modrinth.com/v2/project/{name}/version?limit=20")
        }
        ("endoflife.date", [name]) => format!("https://endoflife.date/api/v1/products/{name}/"),
        ("huggingface.co", [name] | [name, "models"]) if !HUGGING_FACE.contains(name) => {
            format!(
                "https://huggingface.co/api/models?author={name}&sort=createdAt&direction=-1&limit=20"
            )
        }
        ("store.steampowered.com", ["app", id] | ["app", id, _] | ["news", "app", id, ..])
        | ("steamcommunity.com", ["app" | "games", id] | ["app" | "games", id, "announcements"])
            if number(id) =>
        {
            // The language of the page, or that of the posts: Valve, CD
            // PROJEKT RED and Rockstar translate their news.
            let own = Some(crate::words::steam()).filter(|own| *own != "english");
            let language = query("l").or(own.map(Into::into));
            let language = language.map_or(String::new(), |l| format!("?l={l}"));
            format!("https://store.steampowered.com/feeds/news/app/{id}/{language}")
        }
        ("steamcommunity.com", ["sharedfiles" | "workshop", "filedetails"]) => format!(
            "https://steamcommunity.com/sharedfiles/filedetails/changelog/{}",
            query("id").filter(|id| number(id))?
        ),
        ("store.steampowered.com", ["news"]) => {
            "https://store.steampowered.com/feeds/news/".to_string()
        }
        // A tag of the forum, in the order of the page or the newest first.
        ("pathofexile2.com", ["community", tag] | ["community", tag, "new" | "top"])
            if !matches!(*tag, "new" | "top" | "search" | "post" | "new-post") =>
        {
            crate::poe2::list(Some(tag))
        }
        ("pathofexile2.com", ["community"] | ["community", "new" | "top"]) => {
            crate::poe2::list(None)
        }
        (
            "steamcommunity.com",
            [kind @ ("games" | "groups"), name]
            | [kind @ ("games" | "groups"), name, "announcements"],
        ) => {
            format!("https://steamcommunity.com/{kind}/{name}/rss/")
        }
        ("github.com", [owner, name, "releases", ..]) => {
            format!("https://github.com/{owner}/{name}/releases.atom")
        }
        ("github.com", [owner, name, "tags"]) => {
            format!("https://github.com/{owner}/{name}/tags.atom")
        }
        ("github.com", [owner, name, "commits", branch @ ..]) if !branch.is_empty() => {
            let branch = branch.join("/");
            let branch = branch.strip_suffix(".atom").unwrap_or(&branch);
            format!("https://github.com/{owner}/{name}/commits/{branch}.atom")
        }
        ("dev.to", ["t", tag, ..]) => format!("https://dev.to/feed/tag/{tag}"),
        ("arxiv.org", ["list", category, ..]) => format!("https://rss.arxiv.org/rss/{category}"),
        (_, ["questions", "tagged", tag])
            if stack(site) && !tag.contains('+') && !tag.contains("%20") =>
        {
            format!("https://{site}/feeds/tag/{tag}")
        }
        (_, ["questions", id, ..]) if stack(site) && number(id) => {
            format!("https://{site}/feeds/question/{id}")
        }
        (_, [word, group]) if PEPPER.contains(&(site, word)) => {
            format!("https://{host}/rss/{word}/{group}")
        }
        ("filmweb.pl", ["news"]) => "https://www.filmweb.pl/feed/news/latest".to_string(),
        ("kickstarter.com", ["projects", owner, name, ..]) => {
            format!("https://www.kickstarter.com/projects/{owner}/{name}/posts.atom")
        }
        ("royalroad.com", ["fiction", id, ..]) if number(id) => {
            format!("https://www.royalroad.com/fiction/syndication/{id}")
        }
        ("webtoons.com", [language, genre, name, "list"]) => format!(
            "https://www.webtoons.com/{language}/{genre}/{name}/rss?title_no={}",
            query("title_no").filter(|id| number(id))?
        ),
        ("letterboxd.com", [member]) if !LETTERBOXD.contains(member) => {
            format!("https://letterboxd.com/{member}/rss/")
        }
        ("myanimelist.net", ["profile", member]) => {
            format!("https://myanimelist.net/rss.php?type=rw&u={member}")
        }
        _ => return None,
    };
    // Already the feed's address.
    (feed != page).then_some(feed)
}

fn stack(site: &str) -> bool {
    STACKS.contains(&site) || site.ends_with(".stackexchange.com")
}

/// A site whose addresses lead to no feed, whatever is tried: what to say
/// about `page`.
pub fn no_feed(page: &str) -> Option<String> {
    let url = Url::parse(page).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let mut parts = url.path_segments()?.filter(|s| !s.is_empty());
    let site = ["www.", "m.", "old."]
        .iter()
        .find_map(|start| host.strip_prefix(start))
        .unwrap_or(&host);
    match site {
        "x.com" | "twitter.com" => {
            let name = parts.next().unwrap_or("name");
            Some(format!(
                "{site} has no feeds; with an RSSHub of your own: rsshub://twitter/user/{name} (Settings.RssHub)"
            ))
        }
        "play.google.com" if parts.next() == Some("apps") => Some(
            "Google Play shows what testers get only to an account in the test. The version of everybody else: https://play.google.com/store/apps/details?id=…"
                .to_string(),
        ),
        "discord.com" if parts.next() == Some("channels") => Some(
            "a Discord channel is read with \"Discord\" in the channel, not with RSS".to_string(),
        ),
        "instagram.com" | "facebook.com" | "threads.com" | "threads.net" | "tiktok.com"
        | "linkedin.com" | "open.spotify.com" => Some(format!("{site} has no feeds")),
        "twitch.tv" if crate::twitch::channel(page).is_none() && url.fragment() != Some("list") => Some(
            "twitch.tv has no feeds; when a channel is live: https://www.twitch.tv/name, its last videos: https://www.twitch.tv/name#list"
                .to_string(),
        ),
        "reddit.com" => Some("reddit.com ended its feeds in November 2026".to_string()),
        _ => None,
    }
}

/// The feed that the page itself has somewhere in its data, not as a link: a
/// podcast at Apple, a musician at SoundCloud, a studio at Steam.
pub fn feed_in_page(page: &str, html: &str) -> Option<String> {
    static PODCAST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""feedUrl":"(https?://[^"\\]+)""#).expect("static regex"));
    static MUSICIAN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"soundcloud://users:(\d+)").expect("static regex"));
    let url = Url::parse(page).ok()?;
    match url.host_str()? {
        "podcasts.apple.com" => Some(PODCAST.captures(html)?[1].to_string()),
        "soundcloud.com" => Some(format!(
            "https://feeds.soundcloud.com/users/soundcloud:users:{}/sounds.rss",
            &MUSICIAN.captures(html)?[1]
        )),
        "store.steampowered.com" => crate::steam_new::of_creator(page, html),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_and_their_feeds() {
        for (page, feed) in [
            (
                "https://pypi.org/project/ruff/",
                "https://pypi.org/rss/project/ruff/releases.xml",
            ),
            ("https://pypi.org/project/ruff/0.14.9/#history", ""),
            (
                "https://galaxystore.samsung.com/detail/com.samsung.android.goodlock?langCd=pl",
                "https://galaxystore.samsung.com/api/detail/com.samsung.android.goodlock",
            ),
            (
                "https://chromiumdash.appspot.com/releases?platform=Android",
                "https://chromiumdash.appspot.com/fetch_releases?platform=Android&num=3",
            ),
            (
                "https://chromiumdash.appspot.com/releases",
                "https://chromiumdash.appspot.com/fetch_releases?num=3",
            ),
            (
                "https://crates.io/crates/tokio",
                "https://static.crates.io/rss/crates/tokio.xml",
            ),
            (
                "https://crates.io/crates/tokio/versions",
                "https://static.crates.io/rss/crates/tokio.xml",
            ),
            (
                "https://rubygems.org/gems/rails",
                "https://rubygems.org/gems/rails/versions.atom",
            ),
            (
                "https://www.nuget.org/packages/Newtonsoft.Json",
                "https://www.nuget.org/packages/Newtonsoft.Json/atom.xml",
            ),
            (
                "https://www.nuget.org/packages/Newtonsoft.Json/atom.xml",
                "",
            ),
            (
                "https://packagist.org/packages/monolog/monolog",
                "https://packagist.org/feeds/package.monolog/monolog.rss",
            ),
            (
                "https://flathub.org/pl/apps/org.mozilla.firefox",
                "https://flathub.org/api/v2/appstream/org.mozilla.firefox",
            ),
            ("https://flathub.org/apps/collection/popular", ""),
            (
                "https://aur.archlinux.org/packages/yay",
                "https://aur.archlinux.org/rpc/v5/info/yay",
            ),
            (
                "https://archlinux.org/packages/extra/x86_64/mesa/",
                "https://archlinux.org/packages/extra/x86_64/mesa/json/",
            ),
            ("https://archlinux.org/packages/", ""),
            (
                "https://www.npmjs.com/package/vite?activeTab=versions",
                "https://registry.npmjs.org/-/package/vite/dist-tags",
            ),
            (
                "https://www.npmjs.com/package/@anthropic-ai/claude-code",
                "https://registry.npmjs.org/-/package/@anthropic-ai%2Fclaude-code/dist-tags",
            ),
            (
                "https://addons.mozilla.org/pl/firefox/addon/ublock-origin/",
                "https://addons.mozilla.org/api/v5/addons/addon/ublock-origin/",
            ),
            (
                "https://apps.apple.com/pl/app/discord/id985746746",
                "https://itunes.apple.com/lookup?id=985746746&country=pl",
            ),
            (
                "https://open-vsx.org/extension/rust-lang/rust-analyzer",
                "https://open-vsx.org/api/rust-lang/rust-analyzer",
            ),
            (
                "https://modrinth.com/mod/sodium/versions",
                "https://api.modrinth.com/v2/project/sodium/version?limit=20",
            ),
            ("https://modrinth.com/mods", ""),
            (
                "https://endoflife.date/linux",
                "https://endoflife.date/api/v1/products/linux/",
            ),
            (
                "https://huggingface.co/Qwen",
                "https://huggingface.co/api/models?author=Qwen&sort=createdAt&direction=-1&limit=20",
            ),
            ("https://huggingface.co/blog", ""),
            (
                "https://store.steampowered.com/app/730/CounterStrike_2/",
                "https://store.steampowered.com/feeds/news/app/730/",
            ),
            (
                "https://store.steampowered.com/app/730?l=polish&cc=pl",
                "https://store.steampowered.com/feeds/news/app/730/?l=polish",
            ),
            // One game's discounts (`free_games`).
            (
                "https://store.steampowered.com/app/730/CounterStrike_2/#sales",
                "",
            ),
            (
                "https://store.steampowered.com/news/app/730/view/123",
                "https://store.steampowered.com/feeds/news/app/730/",
            ),
            (
                "https://store.steampowered.com/news/",
                "https://store.steampowered.com/feeds/news/",
            ),
            ("https://store.steampowered.com/feeds/news/app/730/", ""),
            (
                "https://steamcommunity.com/games/730/announcements",
                "https://store.steampowered.com/feeds/news/app/730/",
            ),
            (
                "https://steamcommunity.com/app/730",
                "https://store.steampowered.com/feeds/news/app/730/",
            ),
            ("https://steamcommunity.com/app/730/workshop/", ""),
            (
                "https://steamcommunity.com/sharedfiles/filedetails/?id=2009463077&searchtext=x",
                "https://steamcommunity.com/sharedfiles/filedetails/changelog/2009463077",
            ),
            ("https://steamcommunity.com/sharedfiles/filedetails/", ""),
            (
                "https://steamcommunity.com/games/CSGO/announcements/",
                "https://steamcommunity.com/games/CSGO/rss/",
            ),
            (
                "https://steamcommunity.com/groups/SteamClientBeta",
                "https://steamcommunity.com/groups/SteamClientBeta/rss/",
            ),
            ("https://steamcommunity.com/groups/SteamClientBeta/rss/", ""),
            (
                "https://github.com/yhymid/XFeeder/releases/latest",
                "https://github.com/yhymid/XFeeder/releases.atom",
            ),
            (
                "https://github.com/yhymid/XFeeder/tags",
                "https://github.com/yhymid/XFeeder/tags.atom",
            ),
            (
                "https://github.com/yhymid/XFeeder/commits/Beta/",
                "https://github.com/yhymid/XFeeder/commits/Beta.atom",
            ),
            ("https://github.com/yhymid/XFeeder/commits/Beta.atom", ""),
            ("https://github.com/yhymid/XFeeder/commits", ""),
            (
                "https://gitlab.gnome.org/GNOME/gimp/-/releases",
                "https://gitlab.gnome.org/GNOME/gimp/-/releases.atom",
            ),
            (
                "https://gitlab.com/inkscape/inkscape/-/tags",
                "https://gitlab.com/inkscape/inkscape/-/tags?format=atom",
            ),
            (
                "https://gitlab.com/a/b/c/-/commits/feature/x?ref_type=heads",
                "https://gitlab.com/a/b/c/-/commits/feature/x?format=atom",
            ),
            (
                "https://invent.kde.org/plasma/kwin/-/issues",
                "https://invent.kde.org/plasma/kwin/-/issues.atom?state=opened",
            ),
            ("https://gitlab.com/a/b/-/tags?format=atom", ""),
            ("https://gitlab.com/a/b/-/releases.atom", ""),
            ("https://gitlab.com/a/b/-/merge_requests", ""),
            ("https://a.example/x/-/releases", ""),
            ("https://github.com/yhymid/XFeeder", ""),
            ("https://github.com/yhymid/XFeeder/releases.atom", ""),
            ("https://dev.to/t/rust", "https://dev.to/feed/tag/rust"),
            (
                "https://arxiv.org/list/cs.LG/recent",
                "https://rss.arxiv.org/rss/cs.LG",
            ),
            (
                "https://stackoverflow.com/questions/tagged/rust?tab=Newest",
                "https://stackoverflow.com/feeds/tag/rust",
            ),
            ("https://stackoverflow.com/questions/tagged/rust+tokio", ""),
            (
                "https://unix.stackexchange.com/questions/1234/how-to",
                "https://unix.stackexchange.com/feeds/question/1234",
            ),
            ("https://example.com/questions/1234/how-to", ""),
            (
                "https://www.pepper.pl/grupa/gry",
                "https://www.pepper.pl/rss/grupa/gry",
            ),
            ("https://www.pepper.pl/rss/grupa/gry", ""),
            ("https://www.pepper.pl/promocje/gra-1", ""),
            (
                "https://nl.pepper.com/groep/gaming",
                "https://nl.pepper.com/rss/groep/gaming",
            ),
            (
                "https://www.filmweb.pl/news",
                "https://www.filmweb.pl/feed/news/latest",
            ),
            (
                "https://www.kickstarter.com/projects/a/b/description",
                "https://www.kickstarter.com/projects/a/b/posts.atom",
            ),
            (
                "https://www.royalroad.com/fiction/21220/mother-of-learning",
                "https://www.royalroad.com/fiction/syndication/21220",
            ),
            ("https://www.royalroad.com/fiction/syndication/21220", ""),
            (
                "https://www.webtoons.com/en/fantasy/tower-of-god/list?title_no=95",
                "https://www.webtoons.com/en/fantasy/tower-of-god/rss?title_no=95",
            ),
            ("https://www.webtoons.com/en/fantasy/tower-of-god/list", ""),
            (
                "https://letterboxd.com/dave/",
                "https://letterboxd.com/dave/rss/",
            ),
            ("https://letterboxd.com/films/", ""),
            ("https://letterboxd.com/film/dune/", ""),
            (
                "https://myanimelist.net/profile/Xinil",
                "https://myanimelist.net/rss.php?type=rw&u=Xinil",
            ),
            ("https://example.com/project/ruff/", ""),
            ("steampics://730", ""),
        ] {
            assert_eq!(feed_url(page).unwrap_or_default(), feed, "{page}");
            // What it leads to is a feed, not another page.
            assert_eq!(feed_url(feed), None, "{feed}");
        }
        // The news of a game in the language of the posts, unless the address
        // says another.
        crate::words::in_polish(|| {
            let game = "https://store.steampowered.com/app/730/CounterStrike_2/";
            let feed = "https://store.steampowered.com/feeds/news/app/730/";
            assert_eq!(feed_url(game), Some(format!("{feed}?l=polish")));
            let english = feed_url(&format!("{game}?l=english"));
            assert_eq!(english, Some(format!("{feed}?l=english")));
            assert_eq!(feed_url(feed), None);
        });
    }

    #[test]
    fn sites_without_feeds() {
        for (page, said) in [
            (
                "https://x.com/nasa",
                "x.com has no feeds; with an RSSHub of your own: rsshub://twitter/user/nasa (Settings.RssHub)",
            ),
            (
                "https://www.instagram.com/nasa/",
                "instagram.com has no feeds",
            ),
            (
                "https://old.reddit.com/r/rust/.rss",
                "reddit.com ended its feeds in November 2026",
            ),
            (
                "https://discord.com/channels/1/2",
                "a Discord channel is read with \"Discord\" in the channel, not with RSS",
            ),
            ("https://discord.com/blog", ""),
            (
                "https://www.twitch.tv/somebody/videos",
                "twitch.tv has no feeds; when a channel is live: https://www.twitch.tv/name, its last videos: https://www.twitch.tv/name#list",
            ),
            ("https://www.twitch.tv/somebody", ""),
            ("https://www.twitch.tv/somebody#list", ""),
            ("https://notx.com/a", ""),
            ("rsshub://twitter/user/nasa", ""),
        ] {
            assert_eq!(no_feed(page).unwrap_or_default(), said, "{page}");
        }
    }

    #[test]
    fn feeds_in_a_pages_data() {
        assert_eq!(
            feed_in_page(
                "https://podcasts.apple.com/us/podcast/darknet-diaries/id1296350485",
                r#"{"data":{"feedUrl":"https://podcast.darknetdiaries.com","id":1}}"#
            )
            .as_deref(),
            Some("https://podcast.darknetdiaries.com")
        );
        assert_eq!(
            feed_in_page(
                "https://soundcloud.com/noisestorm",
                r#"<meta property="al:ios:url" content="soundcloud://users:2485074">"#
            )
            .as_deref(),
            Some("https://feeds.soundcloud.com/users/soundcloud:users:2485074/sounds.rss")
        );
        let other = r#""feedUrl":"https://a.example/rss" soundcloud://users:1"#;
        assert_eq!(feed_in_page("https://example.com/", other), None);
        assert_eq!(feed_in_page("https://soundcloud.com/x", "<html>"), None);
    }
}
