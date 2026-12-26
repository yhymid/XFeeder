//! What a post is about where its title does not say it
//! (`Settings.PostSubject`): the game of a Steam post, the repository of a
//! commit or a release, the package of a new version.
//!
//! "Store Update 2.11.0" from store.steampowered.com could be any of two
//! hundred games: Steam's feeds have only the game's number, also in their
//! own title. Its name is asked for once, right before the first post about
//! the game, and is found in `sent.json` after a restart. A repository and a
//! package stand in the entry's link. Some sources know it themselves
//! (`workshop.rs`, `registries.rs`).
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::js::{self, get};

/// The entry field that carries it to the layouts.
pub const FIELD: &str = "subject";
/// The branch of a commit, from the address of its feed.
const BRANCH: &str = "branch";

const STEAM: &str = "https://store.steampowered.com";
/// A post does not wait longer than this for its game's name.
const TIMEOUT_MS: u64 = 5_000;
/// When Steam is asked again after it gave no name.
const AGAIN: Duration = Duration::from_secs(60 * 60);
/// Characters of a name that are shown.
const LONGEST: usize = 80;

/// On unless `false`.
pub fn enabled(root: &Value) -> bool {
    get(get(root, "Settings"), "PostSubject") != &json!(false)
}

/// The number of the game that a Steam announcement belongs to.
pub fn steam_app(link: &str) -> Option<u32> {
    let url = Url::parse(link).ok()?;
    let parts: Vec<&str> = url.path_segments()?.collect();
    let app = match (url.host_str()?, parts.as_slice()) {
        ("store.steampowered.com", ["news", "app", app, ..])
        | ("steamcommunity.com", ["games" | "app" | "ogg" | "stats", app, ..])
        | ("www.protondb.com", ["app", app]) => app,
        _ => return None,
    };
    app.parse().ok()
}

/// The repository or the package in an entry's link.
fn in_link(link: &str) -> Option<String> {
    const PARTS: [&str; 13] = [
        "releases",
        "tag",
        "tags",
        "commit",
        "commits",
        "compare",
        "issues",
        "pull",
        "pulls",
        "discussions",
        "security",
        "tree",
        "wiki",
    ];
    let url = Url::parse(link).ok()?;
    let host = url.host_str()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    let parts: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    // GitLab: `/group/project/-/releases/v1`.
    if let Some(end) = parts.iter().position(|part| *part == "-") {
        return (end >= 2).then(|| parts[..end].join("/"));
    }
    let forge = ["github.com", "codeberg.org"].contains(&host)
        || ["git.", "gitea.", "forgejo."]
            .iter()
            .any(|start| host.starts_with(start));
    match (host, parts.as_slice()) {
        ("pypi.org", ["project", name, ..])
        | ("modrinth.com", ["project", name, "version", ..]) => Some(name.to_string()),
        (_, [owner, name, part, ..]) if forge && *owner != "orgs" && PARTS.contains(part) => {
            Some(format!("{owner}/{name}"))
        }
        _ => None,
    }
}

/// The branch that a feed of commits is of: the feeds and the APIs of
/// GitHub, GitLab, Gitea and cgit.
fn branch(source: &str) -> Option<String> {
    let url = Url::parse(source).ok()?;
    let asked = |name: &str| {
        let mut pairs = url.query_pairs();
        pairs
            .find(|(key, value)| key == name && !value.is_empty())
            .map(|(_, value)| value.into_owned())
    };
    let parts: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let after = |start: usize| {
        let name = parts.get(start..)?.join("/");
        let name = name.strip_suffix(".atom").unwrap_or(&name);
        Some(crate::text::percent_decode_lossy(name)).filter(|name| !name.is_empty())
    };
    match (url.host_str()?, parts.as_slice()) {
        ("api.github.com", ["repos", _, _, "commits"]) => asked("sha"),
        ("github.com", [_, _, "commits", ..]) => after(3),
        (_, [_, _, "rss" | "atom", "branch", ..]) => after(4),
        (_, [.., "atom"]) => asked("h"),
        _ => {
            let at = parts.windows(2).position(|two| two == ["-", "commits"])?;
            after(at + 2)
        }
    }
}

/// What a post is about, as posts show it: "yhymid/XFeeder · Beta".
pub fn about(entry: &Value) -> Option<String> {
    let subject = js::trimmed_str(get(entry, FIELD))?;
    let branch = js::trimmed_str(get(entry, BRANCH));
    Some(branch.map_or(subject.to_string(), |branch| {
        format!("{subject} · {branch}")
    }))
}

/// Whether the title has the name, or of a repository the last part, as
/// words of its own.
fn says(title: &str, name: &str) -> bool {
    let words = crate::once::words;
    let name = words(name.rsplit('/').next().unwrap_or(name));
    format!(" {} ", words(title)).contains(&format!(" {name} "))
}

/// The sign in front of it.
pub fn sign(link: &Value) -> &'static str {
    let games = [
        "https://store.steampowered.com/",
        "https://steamcommunity.com/",
        "https://www.protondb.com/app/",
    ];
    let link = link.as_str().unwrap_or("");
    match games.iter().any(|site| link.starts_with(site)) {
        true => "🎮",
        false => "📦",
    }
}

#[derive(Default)]
pub struct Subjects {
    /// Names of Steam games; `None` with the time when there was none.
    games: Mutex<HashMap<u32, (Option<String>, Instant)>>,
}

impl Subjects {
    /// The entry with what it is about, when that is known and not said.
    pub async fn attach(
        &self,
        root: &Value,
        source: &str,
        entry: &Value,
        cancel: &CancellationToken,
    ) -> Option<Value> {
        let link = get(entry, "link").as_str()?;
        // A source may know it itself (`workshop.rs`).
        let known = js::truthy(get(entry, FIELD));
        if !enabled(root) || known {
            return (known && !enabled(root)).then(|| {
                let mut entry = entry.clone();
                entry[FIELD] = Value::Null;
                entry
            });
        }
        let subject = match steam_app(link) {
            Some(app) => self.game(STEAM, app, source, cancel).await?,
            None => {
                let title = js::to_string_or_empty(get(entry, "title"));
                in_link(link).filter(|name| !says(&title, name))?
            }
        };
        let mut entry = entry.clone();
        entry[FIELD] = json!(crate::text::cut_text(&subject, LONGEST));
        if link.contains("/commit/")
            && let Some(branch) = branch(source)
        {
            entry[BRANCH] = json!(crate::text::cut_text(&branch, LONGEST));
        }
        Some(entry)
    }

    async fn game(
        &self,
        steam: &str,
        app: u32,
        source: &str,
        cancel: &CancellationToken,
    ) -> Option<String> {
        if let Some((name, at)) = self.games.lock().expect("lock").get(&app)
            && (name.is_some() || at.elapsed() < AGAIN)
        {
            return name.clone();
        }
        let name = match posted_before(source, app) {
            Some(name) => Some(name),
            None => ask(steam, app, cancel).await,
        };
        if name.is_some() || !cancel.is_cancelled() {
            let known = (name.clone(), Instant::now());
            self.games.lock().expect("lock").insert(app, known);
        }
        name
    }
}

/// Whose a feed is where its address has only a number: the channel on
/// YouTube, and the game on Steam once a post has said it.
pub fn of_feed(feed: &str, items: &[Value]) -> Option<String> {
    let first = items.first()?;
    if feed.contains("youtube.com/feeds/videos.xml") {
        let author = js::trimmed_str(get(first, "author"))?;
        let own = !feed.contains("playlist_id=PL");
        let all = items.iter().all(|item| get(item, "author") == author);
        return (own && all).then(|| author.to_string());
    }
    posted_before(feed, steam_app(get(first, "link").as_str()?)?)
}

/// The name in an earlier post about the game.
fn posted_before(source: &str, app: u32) -> Option<String> {
    crate::sent::select(|record| record.source == source)
        .iter()
        .rev()
        .filter(|record| get(&record.entry, "link").as_str().and_then(steam_app) == Some(app))
        .find_map(|record| js::trimmed_str(get(&record.entry, FIELD)).map(str::to_string))
}

async fn ask(steam: &str, app: u32, cancel: &CancellationToken) -> Option<String> {
    let url = format!("{steam}/api/appdetails?appids={app}&filters=basic");
    let answer = crate::http::get(crate::http::Get {
        url: &url,
        headers: vec![("Accept".into(), "application/json".into())],
        cancel,
        timeout_ms: Some(TIMEOUT_MS),
        first: None,
    })
    .await;
    let name = answer.ok().and_then(|answer| {
        let answer: Value = serde_json::from_str(&answer.body).ok()?;
        let game = js::path(&answer, &[&app.to_string(), "data", "name"]);
        js::trimmed_str(game).map(js::collapse_ws)
    });
    crate::diag::expert(
        "delivery.subject",
        json!({ "app": app, "found": name.is_some() }),
    );
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_a_feed_is() {
        let by = |author: &str| json!({ "author": author, "link": "https://youtu.be/x" });
        let feed = "https://www.youtube.com/feeds/videos.xml?channel_id=UC1";
        let own = [by("wasapiku"), by("wasapiku")];
        assert_eq!(of_feed(feed, &own).as_deref(), Some("wasapiku"));
        assert_eq!(of_feed(feed, &[by("a"), by("b")]), None);
        assert_eq!(of_feed(feed, &[]), None);
        assert_eq!(
            of_feed(
                "https://www.youtube.com/feeds/videos.xml?playlist_id=PL1",
                &own
            ),
            None
        );
        assert_eq!(of_feed("https://www.example.com/feed.xml", &own), None);
    }

    #[test]
    fn what_a_link_is_about() {
        let steam = "https://store.steampowered.com/news/app/251570/view/553543412010189339";
        assert_eq!(steam_app(steam), Some(251570));
        assert_eq!(
            steam_app("https://steamcommunity.com/games/730/announcements/detail/1"),
            Some(730)
        );
        assert_eq!(steam_app("https://steamcommunity.com/games/CSGO/a"), None);
        // A free game's page: its title is the name.
        assert_eq!(steam_app("https://store.steampowered.com/app/730/x"), None);
        for (link, name) in [
            (
                "https://github.com/yhymid/Operator/commit/c4cdce78",
                "yhymid/Operator",
            ),
            ("https://github.com/a/b/releases/tag/v1.2", "a/b"),
            ("https://github.com/a/b", ""),
            ("https://github.com/orgs/community/discussions/1", ""),
            ("https://github.blog/a/b/releases", ""),
            (
                "https://gitlab.freedesktop.org/mesa/mesa/-/releases/mesa-26.3.3",
                "mesa/mesa",
            ),
            (
                "https://gitlab.com/group/sub/app/-/tags/v1",
                "group/sub/app",
            ),
            (
                "https://codeberg.org/forgejo/forgejo/releases/tag/v14",
                "forgejo/forgejo",
            ),
            ("https://pypi.org/project/ruff/0.17.8/", "ruff"),
            ("https://blog.example/a/b/releases", ""),
            ("not a link", ""),
        ] {
            assert_eq!(in_link(link).unwrap_or_default(), name, "{link}");
        }
        for (source, name) in [
            (
                "https://github.com/yhymid/XFeeder/commits/Beta.atom",
                "Beta",
            ),
            (
                "https://github.com/a/b/commits/feature/x%2B1.atom",
                "feature/x+1",
            ),
            ("https://github.com/a/b/commits.atom", ""),
            ("https://github.com/a/b/releases.atom", ""),
            (
                "https://api.github.com/repos/a/b/commits?sha=next&per_page=30",
                "next",
            ),
            ("https://api.github.com/repos/a/b/commits", ""),
            (
                "https://gitlab.com/a/b/c/-/commits/main?format=atom",
                "main",
            ),
            (
                "https://codeberg.org/a/b/rss/branch/v14.0/forgejo",
                "v14.0/forgejo",
            ),
            ("https://git.example/cgit/linux.git/atom/?h=wip", "wip"),
            ("https://git.example/cgit/linux.git/atom/", ""),
            ("#steam", ""),
        ] {
            assert_eq!(branch(source).unwrap_or_default(), name, "{source}");
        }
        assert_eq!(sign(&json!(steam)), "🎮");
        let rating = "https://www.protondb.com/app/1245620";
        assert_eq!(
            (sign(&json!(rating)), steam_app(rating)),
            ("🎮", Some(1245620))
        );
        assert_eq!(sign(&json!("https://pypi.org/project/ruff/1/")), "📦");
    }

    #[tokio::test]
    async fn only_what_the_title_leaves_out() {
        let (subjects, cancel) = (Subjects::default(), CancellationToken::new());
        let about = async |root: Value, title: &str, link: &str| {
            let entry = json!({ "title": title, "link": link });
            let named = subjects.attach(&root, "s", &entry, &cancel).await;
            named.map(|entry| entry[FIELD].as_str().unwrap().to_string())
        };
        let commit = "https://github.com/yhymid/XFeeder/commit/1";
        assert_eq!(
            about(json!({}), "Fix a typo", commit).await.as_deref(),
            Some("yhymid/XFeeder")
        );
        assert_eq!(
            about(json!({}), "yhymid pushed XFeeder", commit).await,
            None
        );
        assert_eq!(
            about(json!({}), "XFeeders of the world", commit)
                .await
                .as_deref(),
            Some("yhymid/XFeeder")
        );
        // The branch, from the feed's address; of a commit alone.
        let beta = "https://github.com/yhymid/XFeeder/commits/Beta.atom";
        let entry = json!({ "title": "Fix a typo", "link": commit });
        let named = subjects.attach(&json!({}), beta, &entry, &cancel).await;
        let named = named.unwrap();
        assert_eq!(named[FIELD], "yhymid/XFeeder");
        assert_eq!(
            super::about(&named).as_deref(),
            Some("yhymid/XFeeder · Beta")
        );
        let entry = json!({ "title": "3.1", "link": "https://github.com/a/b/releases/tag/3.1" });
        let named = subjects.attach(&json!({}), beta, &entry, &cancel).await;
        assert_eq!(super::about(&named.unwrap()).as_deref(), Some("a/b"));
        assert_eq!(super::about(&entry), None);
        let off = json!({ "Settings": { "PostSubject": false } });
        assert_eq!(about(off.clone(), "Fix a typo", commit).await, None);
        let workshop = json!({ "title": "Harmony updated", "subject": "RimWorld",
            "link": "https://steamcommunity.com/sharedfiles/filedetails/changelog/1#2" });
        let named = subjects.attach(&off, "s", &workshop, &cancel).await;
        assert_eq!(named.unwrap()[FIELD], Value::Null);
        let same = subjects.attach(&json!({}), "s", &workshop, &cancel).await;
        assert_eq!(same, None, "as it is");
        assert_eq!(about(json!({}), "News", "https://a.example/1").await, None);
    }

    #[tokio::test]
    async fn a_games_name_is_asked_for_once() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let steam = format!("http://{}", server.local_addr().unwrap());
        let asked = std::sync::Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = server.accept().await {
                let mut buffer = vec![0; 4096];
                let n = stream.read(&mut buffer).await.unwrap_or(0);
                let line = String::from_utf8_lossy(&buffer[..n]);
                let path = line.split(' ').nth(1).unwrap_or("").to_string();
                let body = match path.contains("appids=730&") {
                    true => r#"{"730":{"success":true,"data":{"name":"Counter-Strike  2"}}}"#,
                    false => r#"{"999":{"success":false}}"#,
                };
                log.lock().unwrap().push(path);
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });
        let (subjects, cancel) = (Subjects::default(), CancellationToken::new());
        for _ in 0..2 {
            let name = subjects.game(&steam, 730, "subject-test", &cancel).await;
            assert_eq!(name.as_deref(), Some("Counter-Strike 2"));
            let none = subjects.game(&steam, 999, "subject-test", &cancel).await;
            assert_eq!(none, None);
        }
        assert_eq!(asked.lock().unwrap().len(), 2, "{asked:?}");
    }
}
