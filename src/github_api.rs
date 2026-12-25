//! GitHub REST API as a feed source.
//!
//! The Atom feeds on github.com cover commits of one branch (and those are
//! already up to date); the account activity feed comes from GitHub's
//! events, which can lag by days. The REST API gives what the feeds do not,
//! without delay: issues, pull requests, releases, new branches and tags,
//! and commits of private repositories. Use the API URL as a feed:
//!
//! | URL | Entries |
//! |-----|---------|
//! | `https://api.github.com/repos/OWNER/REPO/commits?sha=BRANCH` | commits |
//! | `https://api.github.com/repos/OWNER/REPO/issues?state=all&sort=created` | issues and PRs |
//! | `https://api.github.com/user/issues?filter=all&state=all&sort=created` | issues and PRs of all your repos (token) |
//! | `https://api.github.com/repos/OWNER/REPO/pulls?state=all&sort=created&direction=desc` | PRs |
//! | `https://api.github.com/repos/OWNER/REPO/releases` | releases |
//! | `https://api.github.com/repos/OWNER/REPO/branches` | new branches |
//! | `https://api.github.com/repos/OWNER/REPO/tags` | new tags |
//! | `https://api.github.com/repos/OWNER/REPO/events?per_page=100` | what happened there: comments on commits, new issues, releases, branches, tags, wiki pages |
//! | `https://api.github.com/repos/OWNER/REPO/comments` | comments on commits, the newest |
//!
//! `Auth.GitHubToken` (e.g. `"${GITHUB_TOKEN}"`) is sent only to
//! api.github.com: 5000 requests/hour instead of 60, and private repos.
//! XFeeder only reads (GET) and sends the last ETag, so unchanged lists
//! answer 304. With a token a 304 does not count against the limit;
//! without one it does (GitHub REST docs, "Best practices").

use serde_json::{Value, json};

use crate::js::{self, get};
use crate::parsers::Body;
use crate::words::pick;

pub const HOST: &str = "api.github.com";

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url)
        .ok()
        .is_some_and(|u| u.scheme() == "https" && u.host_str() == Some(HOST))
}

/// The comments on a repository's commits, which GitHub lists the oldest
/// first and cannot sort: asked how many there are, one a page.
pub fn count_comments(url: &str) -> Option<String> {
    let page = url::Url::parse(url).ok().filter(|_| is_api(url))?;
    let (repo, rest) = repo_path(&page)?;
    (rest == ["comments"] && page.query().is_none())
        .then(|| format!("https://{HOST}/repos/{repo}/comments?per_page=1"))
}

/// Where the newest of them are, by the answer's `Link` header: a last page
/// with 10 comments at least (all, when there are fewer).
pub fn newest_comments(url: &str, link: &Value) -> Option<String> {
    let first = url.strip_suffix("/comments?per_page=1")?;
    let last = link
        .as_str()?
        .split(',')
        .find(|part| part.contains("rel=\"last\""))?;
    let address = last.trim().trim_start_matches('<').split('>').next()?;
    let count: usize = query(&url::Url::parse(address).ok()?, "page")?
        .parse()
        .ok()?;
    let size = (20..=40)
        .find(|size| count.saturating_sub(1) % size >= 9)
        .unwrap_or(40);
    let page = count.div_ceil(size);
    Some(format!("{first}/comments?per_page={size}&page={page}"))
}

/// What happened in a repository: often nothing worth a post.
pub fn is_events(url: &str) -> bool {
    is_api(url)
        && url::Url::parse(url)
            .ok()
            .and_then(|url| repo_path(&url))
            .is_some_and(|(_, rest)| rest == ["events"])
}

/// Request headers for api.github.com (the token only when configured).
pub fn headers(root: &Value) -> Vec<(String, String)> {
    let mut out = vec![
        (
            "accept".to_string(),
            "application/vnd.github+json".to_string(),
        ),
        ("x-github-api-version".to_string(), "2022-11-28".to_string()),
    ];
    if let Some(token) = js::trimmed_str(js::path(root, &["Auth", "GitHubToken"]))
        .filter(|t| !t.is_empty() && !t.starts_with("${"))
    {
        out.push(("authorization".to_string(), format!("Bearer {token}")));
    }
    out
}

/// Markdown from GitHub kept as it is, minus issue-template comments and
/// runs of blank lines.
fn plain(text: &str) -> String {
    static COMMENT: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)<!--.*?-->").unwrap());
    static BLANK: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\n[ \t]*\n(?:[ \t]*\n)+").unwrap());
    let text = COMMENT
        .replace_all(&text.replace("\r\n", "\n"), "")
        .into_owned();
    BLANK.replace_all(&text, "\n\n").trim().to_string()
}

fn s(value: &Value) -> String {
    js::to_string_or_empty(value)
}

/// `OWNER/REPO` and the rest of the path for `/repos/OWNER/REPO/...`.
fn repo_path(url: &url::Url) -> Option<(String, Vec<String>)> {
    let parts: Vec<String> = url.path_segments()?.map(str::to_string).collect();
    (parts.len() >= 4 && parts[0] == "repos")
        .then(|| (format!("{}/{}", parts[1], parts[2]), parts[3..].to_vec()))
}

fn query(url: &url::Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

fn first_line(text: &str) -> (String, String) {
    let mut lines = text.splitn(2, '\n');
    let head = lines.next().unwrap_or("").trim().to_string();
    let rest = lines.next().unwrap_or("").trim().to_string();
    (head, rest)
}

fn commit(item: &Value, repo: &str, branch: Option<&str>) -> Option<Value> {
    let link = s(get(item, "html_url"));
    if link.is_empty() {
        return None;
    }
    let (title, rest) = first_line(&s(js::path(item, &["commit", "message"])));
    let author = js::or(&[
        js::path(item, &["author", "login"]),
        js::path(item, &["commit", "author", "name"]),
    ])
    .clone();
    let place = match branch {
        Some(b) => format!("{repo} @ {b}"),
        None => repo.to_string(),
    };
    let sha: String = s(get(item, "sha")).chars().take(7).collect();
    let body = if rest.is_empty() {
        format!("📦 {place} • {sha}")
    } else {
        format!("📦 {place} • {sha}\n\n{rest}")
    };
    Some(json!({
        "title": title,
        "link": link,
        "guid": link,
        "contentSnippet": plain(&body),
        "isoDate": s(js::path(item, &["commit", "committer", "date"])),
        "author": author,
        "enclosure": get(js::path(item, &["author"]), "avatar_url"),
        "categories": ["github", "commit"],
    }))
}

/// The text of an entry that somebody wrote in Markdown: `head`, then the
/// body as it looks on GitHub. (`contentSnippet` keeps it as it was written.)
fn written(mut entry: Value, head: &str, body: &str, repo: &str) -> Value {
    if !crate::text::tidy() || body.trim().is_empty() {
        return entry;
    }
    let link = s(&entry["link"]);
    let mut html = String::new();
    if !head.is_empty() {
        html = format!("<p>{head}</p>");
    }
    html.push_str(&crate::markdown::html(body, repo));
    // A picture in the text says more than the author's face.
    if let Some(picture) = crate::text::first_image_in_html(&html) {
        entry["enclosure"] = json!(picture);
    }
    crate::parsers::with_text(entry, &html, &link)
}

/// A comment on a commit. SteamDB's trackers of Valve's games have one for
/// each new build, written by an AI, with all that changed in the game: a
/// sentence, which is the title, then lists.
fn comment(item: &Value, repo: &str) -> Option<Value> {
    static NOTICE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?s)\r?\n-{3,}\r?\n<sub>.*</sub>\s*$").unwrap()
    });
    let link = s(get(item, "html_url"));
    if link.is_empty() {
        return None;
    }
    let user = s(js::path(item, &["user", "login"]));
    let sha: String = s(get(item, "commit_id")).chars().take(7).collect();
    let body = s(get(item, "body"));
    let said = NOTICE.replace(&body, "");
    let (first, rest) = first_line(said.trim());
    let bot = user.ends_with("[bot]");
    let summary = bot && !rest.is_empty() && first.chars().count() <= 160;
    let (title, text) = match summary && !first.starts_with(['#', '-', '*', '|', '<', '`']) {
        true => (crate::md_changelog::plain(&first), rest.as_str()),
        false => (
            format!("{user} {} {sha}", pick("on commit", "o commicie")),
            said.as_ref(),
        ),
    };
    let head = format!("💬 {repo} • {sha}");
    let entry = json!({
        "title": title.trim_end_matches('.'),
        "link": link,
        "guid": link,
        "contentSnippet": plain(&format!("{head}\n\n{text}")),
        "isoDate": s(get(item, "created_at")),
        "author": user,
        "enclosure": if bot { &Value::Null } else { js::path(item, &["user", "avatar_url"]) },
        "categories": ["github", "comment"],
    });
    Some(written(entry, &head, text, repo))
}

/// What happened in a repository (`/events`): the kinds that say something
/// new and have no list of their own, or are worth reading in one. Pushes,
/// stars, forks, labels and the like are left out.
fn event(item: &Value, repo: &str) -> Option<Value> {
    let about = get(item, "payload");
    let done = s(get(about, "action"));
    match get(item, "type").as_str()? {
        "CommitCommentEvent" => comment(get(about, "comment"), repo),
        "ReleaseEvent" if done == "published" => release(get(about, "release"), repo),
        "IssuesEvent" if done == "opened" => issue(get(about, "issue"), Some(repo)),
        "PullRequestEvent" if done == "opened" => {
            // (Since the end of 2025 without a title.)
            issue(get(about, "pull_request"), Some(repo)).filter(|entry| entry["title"] != "")
        }
        "CreateEvent" => {
            let tag = match get(about, "ref_type").as_str()? {
                "tag" => true,
                "branch" => false,
                _ => return None,
            };
            let mut entry = reference(&json!({ "name": get(about, "ref") }), repo, tag)?;
            entry["contentSnippet"] = entry["title"].clone();
            entry["isoDate"] = get(item, "created_at").clone();
            entry["author"] = js::path(item, &["actor", "login"]).clone();
            Some(entry)
        }
        "GollumEvent" => {
            let page = get(about, "pages").as_array()?.first()?;
            let link = s(get(page, "html_url"));
            let (name, done) = (s(get(page, "title")), s(get(page, "action")));
            let done = match done.as_str() {
                "created" => pick("created", "nowa strona"),
                "edited" => pick("edited", "zmieniona"),
                other => other,
            };
            // Each edit of a page is one.
            let key = format!("{link}#{}", s(get(page, "sha")));
            Some(json!({
                "title": format!("📖 Wiki: {name} ({done})"),
                "link": link,
                "guid": key,
                "identityKey": key,
                "contentSnippet": format!("📖 {name} {} {repo}: {done}", pick("in the wiki of", "w wiki projektu")),
                "isoDate": s(get(item, "created_at")),
                "author": js::path(item, &["actor", "login"]),
                "categories": ["github", "wiki"],
            }))
        }
        _ => None,
    }
}

fn issue(item: &Value, repo: Option<&str>) -> Option<Value> {
    let link = s(get(item, "html_url"));
    if link.is_empty() {
        return None;
    }
    let repo = repo
        .map(str::to_string)
        .unwrap_or_else(|| s(js::path(item, &["repository", "full_name"])));
    let is_pr = !get(item, "pull_request").is_null() || !get(item, "head").is_null();
    let (icon, kind) = if is_pr {
        ("🔀", "Pull request")
    } else {
        ("🐞", pick("Issue", "Zgłoszenie"))
    };
    let number = s(get(item, "number"));
    let user = s(js::path(item, &["user", "login"]));
    let body = s(get(item, "body"));
    let head = format!("{icon} {kind} #{number} {} {repo}", pick("in", "w"));
    let mut text = head.clone();
    if !body.trim().is_empty() {
        text.push_str("\n\n");
        text.push_str(&body);
    }
    let entry = json!({
        "title": s(get(item, "title")),
        "link": link,
        "guid": link,
        "contentSnippet": plain(&text),
        "isoDate": s(get(item, "created_at")),
        "author": user,
        "enclosure": js::path(item, &["user", "avatar_url"]),
        "categories": ["github", if is_pr { "pull" } else { "issue" }],
    });
    Some(written(entry, &head, &body, &repo))
}

fn release(item: &Value, repo: &str) -> Option<Value> {
    let link = s(get(item, "html_url"));
    if link.is_empty() || get(item, "draft") == &Value::Bool(true) {
        return None;
    }
    let tag = s(get(item, "tag_name"));
    let name = s(get(item, "name"));
    let pre = if get(item, "prerelease") == &Value::Bool(true) {
        pick(" (pre-release)", " (wersja testowa)")
    } else {
        ""
    };
    let head = match pick("", "pl") {
        "" => format!("🚀 Release {tag}{pre} of {repo}"),
        _ => format!("🚀 Wydanie {tag}{pre} projektu {repo}"),
    };
    let mut text = head.clone();
    let body = s(get(item, "body"));
    if !body.trim().is_empty() {
        text.push_str("\n\n");
        text.push_str(&body);
    }
    let entry = json!({
        "title": if name.trim().is_empty() { tag.clone() } else { name },
        "link": link,
        "guid": link,
        "contentSnippet": plain(&text),
        "isoDate": s(js::or(&[get(item, "published_at"), get(item, "created_at")])),
        "author": js::path(item, &["author", "login"]),
        "enclosure": js::path(item, &["author", "avatar_url"]),
        "categories": ["github", "release"],
    });
    Some(written(entry, &head, &body, repo))
}

/// Branches and tags carry no date: they are new when first seen (the
/// first check only records them, as with any new feed).
fn reference(item: &Value, repo: &str, tag: bool) -> Option<Value> {
    let name = s(get(item, "name"));
    if name.is_empty() {
        return None;
    }
    let link = if tag {
        format!("https://github.com/{repo}/releases/tag/{name}")
    } else {
        format!("https://github.com/{repo}/tree/{name}")
    };
    let commit = s(js::path(item, &["commit", "sha"]));
    let sha: String = commit.chars().take(7).collect();
    let what = if tag {
        pick("🏷️ New tag", "🏷️ Nowy tag")
    } else {
        pick("🌿 New branch", "🌿 Nowa gałąź")
    };
    let title = format!("{what} {name} {} {repo}", pick("in", "w"));
    let mut entry = json!({
        "title": title,
        "link": link,
        "guid": format!("{link}#{}", if tag { "tag" } else { "branch" }),
        "contentSnippet": format!("{title} • {sha}"),
        "categories": ["github", if tag { "tag" } else { "branch" }],
    });
    // The title says the rest.
    if crate::text::tidy() && !sha.is_empty() {
        let text = format!("Commit [{sha}](https://github.com/{repo}/commit/{commit})");
        entry["contentText"] = json!(text);
    }
    Some(entry)
}

/// Parser for api.github.com list endpoints.
pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let (Ok(parsed), Some(Value::Array(items))) = (url::Url::parse(url), body.json.as_ref()) else {
        return Vec::new();
    };
    let user_issues = matches!(parsed.path(), "/user/issues" | "/issues");
    let route = repo_path(&parsed);
    let map = |item: &Value| -> Option<Value> {
        if user_issues {
            return issue(item, None);
        }
        let (repo, rest) = route.as_ref()?;
        match rest.first().map(String::as_str) {
            Some("commits") if rest.len() == 1 => {
                commit(item, repo, query(&parsed, "sha").as_deref())
            }
            Some("issues" | "pulls") if rest.len() == 1 => issue(item, Some(repo)),
            Some("releases") if rest.len() == 1 => release(item, repo),
            Some("branches") if rest.len() == 1 => reference(item, repo, false),
            Some("tags") if rest.len() == 1 => reference(item, repo, true),
            Some("comments") if rest.len() == 1 => comment(item, repo),
            Some("events") if rest.len() == 1 => event(item, repo),
            _ => None,
        }
    };
    let mut entries: Vec<Value> = items.iter().filter_map(map).collect();
    let oldest_first = route
        .as_ref()
        .is_some_and(|(_, rest)| rest == &["comments"]);
    if oldest_first {
        entries.reverse();
    }
    for entry in &mut entries {
        entry["whole"] = json!(true);
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(value: Value) -> Body {
        Body::new(value.to_string())
    }

    #[test]
    fn commits_issues_releases_branches() {
        let commits = parse(
            "https://api.github.com/repos/yhymid/XFeeder/commits?sha=3.0-beta",
            &body(json!([{
                "sha": "6cebcde0123456",
                "html_url": "https://github.com/yhymid/XFeeder/commit/6cebcde0123456",
                "commit": { "message": "Merge Steam posts\n\nLonger text.\n\nCo-Authored-By: x", "committer": { "date": "2026-11-21T02:24:26Z" }, "author": { "name": "yhym" } },
                "author": { "login": "yhymid", "avatar_url": "https://avatars.githubusercontent.com/u/1?v=4" }
            }])),
        );
        assert_eq!(commits[0]["title"], "Merge Steam posts");
        assert_eq!(commits[0]["author"], "yhymid");
        assert!(
            commits[0]["contentSnippet"]
                .as_str()
                .unwrap()
                .starts_with("📦 yhymid/XFeeder @ 3.0-beta • 6cebcde")
        );

        let issues = parse(
            "https://api.github.com/user/issues?filter=all&state=all",
            &body(json!([
                { "html_url": "https://github.com/yhymid/XUninstaller/issues/6", "number": 6, "title": "Crash", "body": "Steps", "created_at": "2026-11-14T03:27:50Z", "user": { "login": "a", "avatar_url": "https://avatars.githubusercontent.com/u/2?v=4" }, "repository": { "full_name": "yhymid/XUninstaller" } },
                { "html_url": "https://github.com/yhymid/XFeeder/pull/7", "number": 7, "title": "PR", "body": null, "created_at": "2026-11-15T00:00:00Z", "user": { "login": "b" }, "pull_request": {}, "repository": { "full_name": "yhymid/XFeeder" } }
            ])),
        );
        assert_eq!(
            issues[0]["contentSnippet"],
            "🐞 Issue #6 in yhymid/XUninstaller\n\nSteps"
        );
        assert_eq!(
            issues[1]["contentSnippet"],
            "🔀 Pull request #7 in yhymid/XFeeder"
        );

        let releases = parse(
            "https://api.github.com/repos/yhymid/XUninstaller/releases",
            &body(json!([
                { "html_url": "https://github.com/yhymid/XUninstaller/releases/tag/v0.1.0", "tag_name": "v0.1.0", "name": "", "body": "Notes", "published_at": "2026-11-14T00:00:00Z", "author": { "login": "yhymid" } },
                { "html_url": "https://x/draft", "tag_name": "v9", "draft": true }
            ])),
        );
        assert_eq!(releases.len(), 1, "drafts skipped");
        assert_eq!(plain("a\r\n<!-- template -->\r\n\r\n\r\n\r\nb"), "a\n\nb");
        assert_eq!(releases[0]["title"], "v0.1.0");

        let branches = parse(
            "https://api.github.com/repos/yhymid/XFeeder/branches",
            &body(json!([{ "name": "3.0-beta", "commit": { "sha": "abcdef123" } }])),
        );
        assert_eq!(
            branches[0]["link"],
            "https://github.com/yhymid/XFeeder/tree/3.0-beta"
        );
        assert_eq!(
            branches[0]["title"],
            "🌿 New branch 3.0-beta in yhymid/XFeeder"
        );
        assert_eq!(
            branches[0]["contentText"],
            "Commit [abcdef1](https://github.com/yhymid/XFeeder/commit/abcdef123)"
        );
        crate::words::in_polish(|| {
            let list = |what: &str, item: Value| {
                let url = format!("https://api.github.com/repos/yhymid/XFeeder/{what}");
                let entry = parse(&url, &body(json!([item]))).remove(0);
                (s(&entry["title"]), s(&entry["contentSnippet"]))
            };
            let (title, _) = list(
                "tags",
                json!({ "name": "v3.1", "commit": { "sha": "abcdef123" } }),
            );
            assert_eq!(title, "🏷️ Nowy tag v3.1 w yhymid/XFeeder");
            let link = "https://github.com/yhymid/XFeeder/1";
            let (_, text) = list(
                "issues",
                json!({ "html_url": link, "number": 6, "title": "Crash" }),
            );
            assert_eq!(text, "🐞 Zgłoszenie #6 w yhymid/XFeeder");
            let (_, text) = list(
                "releases",
                json!({ "html_url": link, "tag_name": "v4", "prerelease": true }),
            );
            assert_eq!(
                text,
                "🚀 Wydanie v4 (wersja testowa) projektu yhymid/XFeeder"
            );
        });

        // Other hosts and unknown endpoints are left to the other parsers.
        assert!(parse("https://example.com/repos/a/b/commits", &body(json!([{}]))).is_empty());
        assert!(
            parse(
                "https://api.github.com/repos/a/b/events",
                &body(json!([{ "id": "1" }]))
            )
            .is_empty()
        );
    }

    /// As `SteamTracking/GameTracking` writes them
    /// (`.github/actions/commit-summary`).
    #[test]
    fn a_build_in_words() {
        let sha = "0123456789012345678901234567890123456789";
        let summary = json!({
            "html_url": format!("https://github.com/SteamTracking/GameTracking-Deadlock/commit/{sha}#commitcomment-17"),
            "id": 17, "commit_id": sha, "created_at": "2026-12-21T22:10:00Z",
            "user": { "login": "github-actions[bot]", "avatar_url": "https://avatars.githubusercontent.com/in/15368?v=4" },
            "body": "Adds the hero **Apollo** and reworks `Mystic Shot`.\n\n### Heroes\n- Apollo: health 550 → 600\n  - bullet damage 5.5 → 6\n- Haze\n\n### Assets\n- Maps changed: `dl_midtown`\n\n\n---\n<sub>This summary was generated by AI and may contain mistakes.</sub>\n"
        });
        let repo = "SteamTracking/GameTracking-Deadlock";
        let api = format!("https://api.github.com/repos/{repo}");
        let before = json!({ "html_url": "https://github.com/a/b/commit/1#commitcomment-1", "commit_id": sha, "body": "x", "user": { "login": "ann" } });
        let one = parse(&format!("{api}/comments"), &body(json!([before, summary])));
        assert_eq!(one.len(), 2);
        assert_eq!(
            one[0]["title"],
            "Adds the hero Apollo and reworks Mystic Shot"
        );
        assert_eq!(one[0]["enclosure"], Value::Null, "not the bot's face");
        assert_eq!(
            one[0]["contentText"],
            "💬 SteamTracking/GameTracking-Deadlock • 0123456\n\n**Heroes**\n• Apollo: health 550 → 600\n\u{2003}◦ bullet damage 5.5 → 6\n• Haze\n\n**Assets**\n• Maps changed: `dl_midtown`"
        );

        // The same among the events; what is no news is left out.
        let event = |kind: &str, payload: Value| {
            json!({ "type": kind, "payload": payload, "actor": { "login": "ann" },
                    "created_at": "2026-12-21T22:10:01Z", "repo": { "name": repo } })
        };
        let issue = json!({ "html_url": "https://github.com/a/b/issues/1", "number": 1, "title": "Broken", "body": "**It** is, see #2.", "user": { "login": "ann" } });
        let release = json!({ "html_url": "https://github.com/a/b/releases/tag/v1", "tag_name": "v1", "name": "One", "body": "![shot](https://x.example/shot.png)\n* Fix by @ann in https://github.com/SteamTracking/GameTracking-Deadlock/pull/3", "author": { "login": "ann", "avatar_url": "https://avatars.githubusercontent.com/u/9?v=4" } });
        let pages = json!([{ "title": "Home", "action": "edited", "sha": "abc", "html_url": "https://github.com/a/b/wiki/Home" }]);
        let events = json!([
            event("WatchEvent", json!({ "action": "started" })),
            event("CommitCommentEvent", json!({ "comment": summary })),
            event("PushEvent", json!({ "ref": "refs/heads/master" })),
            event("IssuesEvent", json!({ "action": "opened", "issue": issue })),
            event("IssuesEvent", json!({ "action": "closed", "issue": issue })),
            event(
                "ReleaseEvent",
                json!({ "action": "published", "release": release })
            ),
            event("CreateEvent", json!({ "ref_type": "tag", "ref": "v1" })),
            event(
                "CreateEvent",
                json!({ "ref_type": "repository", "ref": null })
            ),
            event(
                "PullRequestEvent",
                json!({ "action": "opened", "pull_request": { "html_url": "https://github.com/a/b/pull/4", "number": 4, "head": {} } })
            ),
            event("GollumEvent", json!({ "pages": pages })),
        ]);
        assert!(is_events(&format!("{api}/events?per_page=100")));
        assert!(!is_events(&format!("{api}/issues/events")));
        let entries = parse(&format!("{api}/events?per_page=100"), &body(events));
        let titles: Vec<_> = entries
            .iter()
            .map(|e| e["title"].as_str().unwrap())
            .collect();
        assert_eq!(
            titles,
            [
                "Adds the hero Apollo and reworks Mystic Shot",
                "Broken",
                "One",
                "🏷️ New tag v1 in SteamTracking/GameTracking-Deadlock",
                "📖 Wiki: Home (edited)",
            ]
        );
        assert_eq!(entries[0], one[0]);
        assert_eq!(
            entries[1]["contentText"],
            "🐞 Issue #1 in SteamTracking/GameTracking-Deadlock\nIt is, see [#2](https://github.com/SteamTracking/GameTracking-Deadlock/issues/2)."
        );
        assert_eq!(entries[2]["enclosure"], "https://x.example/shot.png");
        assert_eq!(
            entries[2]["contentText"],
            "🚀 Release v1 of SteamTracking/GameTracking-Deadlock\n• Fix by @ann in [#3](https://github.com/SteamTracking/GameTracking-Deadlock/pull/3)"
        );
        assert_eq!(entries[3]["isoDate"], "2026-12-21T22:10:01Z");
        let person = parse(
            &format!("{api}/comments"),
            &body(
                json!([{ "html_url": "https://github.com/a/b/commit/1#commitcomment-2", "commit_id": sha, "body": "Why?\n\nIt worked.", "user": { "login": "ann" } }]),
            ),
        );
        assert_eq!(person[0]["title"], "ann on commit 0123456");
    }

    #[test]
    fn the_newest_comments_are_on_the_last_page() {
        let feed = "https://api.github.com/repos/o/r/comments";
        let count = count_comments(feed).unwrap();
        assert_eq!(count, format!("{feed}?per_page=1"));
        for other in [
            "https://api.github.com/repos/o/r/comments?per_page=100",
            "https://api.github.com/repos/o/r/issues/comments",
            "https://api.github.com/repos/o/r/commits",
            "https://example.com/repos/o/r/comments",
        ] {
            assert!(count_comments(other).is_none(), "{other}");
        }
        let link = |last: usize| {
            json!(format!(
                "<https://api.github.com/repositories/1/comments?per_page=1&page=2>; rel=\"next\", <https://api.github.com/repositories/1/comments?per_page=1&page={last}>; rel=\"last\""
            ))
        };
        for (many, asked) in [
            (2, "per_page=40&page=1"),
            (12, "per_page=20&page=1"),
            (100, "per_page=20&page=5"),
            // (Pages of 20 would leave one on the last.)
            (101, "per_page=21&page=5"),
            (1234, "per_page=20&page=62"),
        ] {
            let page = newest_comments(&count, &link(many)).unwrap();
            assert_eq!(page, format!("{feed}?{asked}"), "{many}");
        }
        // One comment or none has no other page.
        assert!(newest_comments(&count, &Value::Null).is_none());
        assert!(newest_comments(feed, &link(7)).is_none());
    }

    #[test]
    fn markdown_looks_as_on_github() {
        let issues = parse(
            "https://api.github.com/repos/a/b/issues?state=all",
            &body(
                json!([{ "html_url": "https://github.com/a/b/issues/1", "number": 1, "title": "Broken", "body": "**It** is, see #2.", "user": { "login": "ann", "avatar_url": "https://avatars.githubusercontent.com/u/9?v=4" } }]),
            ),
        );
        assert_eq!(
            issues[0]["contentText"],
            "🐞 Issue #1 in a/b\nIt is, see [#2](https://github.com/a/b/issues/2)."
        );
        // (As it was written, as before: other targets and filters.)
        assert_eq!(
            issues[0]["contentSnippet"],
            "🐞 Issue #1 in a/b\n\n**It** is, see #2."
        );
        let releases = parse(
            "https://api.github.com/repos/a/b/releases",
            &body(
                json!([{ "html_url": "https://github.com/a/b/releases/tag/v1", "tag_name": "v1", "name": "One", "body": "![shot](https://x.example/shot.png)\n* Fix by @ann in https://github.com/a/b/pull/3", "author": { "login": "ann", "avatar_url": "https://avatars.githubusercontent.com/u/9?v=4" } }]),
            ),
        );
        assert_eq!(releases[0]["enclosure"], "https://x.example/shot.png");
        assert_eq!(
            releases[0]["contentText"],
            "🚀 Release v1 of a/b\n• Fix by @ann in [#3](https://github.com/a/b/pull/3)"
        );
    }

    #[test]
    fn token_only_when_configured() {
        let none = headers(&json!({}));
        assert!(none.iter().all(|(k, _)| k != "authorization"));
        let unresolved = headers(&json!({ "Auth": { "GitHubToken": "${GITHUB_TOKEN}" } }));
        assert!(unresolved.iter().all(|(k, _)| k != "authorization"));
        let set = headers(&json!({ "Auth": { "GitHubToken": "abc" } }));
        assert!(set.contains(&("authorization".into(), "Bearer abc".into())));
    }
}
