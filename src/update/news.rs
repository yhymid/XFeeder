//! What there is for an update (`update.rs`): the newest release, or the
//! newest commit of Beta that passed its tests. Two or three requests to
//! GitHub, which takes 60 an hour from an address without a login.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use super::{Branch, Build};
use crate::js;

/// Whose releases and source: `owner/name`, or the address of an API like
/// GitHub's for one repository. For forks and tests, and only from the
/// environment of the process: not what the dashboard can write.
pub const REPOSITORY: &str = "XFEEDER_UPDATE_REPO";
/// The first version that can update itself. An older one would close the way
/// back.
const FIRST: [u64; 3] = [3, 2, 1];
/// The program in a release.
pub const PACKAGE: &str = "XFeeder.zip";
/// So many commits are looked through for the one that runs.
const COMMITS: usize = 30;

/// What an update would bring.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub branch: Branch,
    /// (Beta: the version stands in the source, and is empty here.)
    pub build: Build,
    /// "3.3 - Midnight Update", or the title of the newest commit.
    pub name: String,
    pub at: String,
    /// The page where all of it stands: the release, or the commits between
    /// what runs and the newest one.
    pub link: String,
    /// What is new, in short: headings of the release, titles of the commits.
    pub changes: Vec<String>,
    /// How many commits Beta is ahead; `None`: more than were looked through.
    pub ahead: Option<usize>,
    /// It is what runs.
    pub same: bool,
    /// What runs is newer: a commit whose tests have not passed yet.
    pub older: bool,
    /// It cannot update itself, or is not for this computer.
    pub unfit: Option<Unfit>,
    /// Where the ZIP file is, and its SHA-256 if GitHub says it.
    pub file: String,
    pub sha256: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// A release from before updates.
    TooOld,
    /// Releases are for Linux on x86-64.
    OtherComputer,
}

/// The address of the repository's API.
pub fn api() -> String {
    let own = || {
        let home = env!("CARGO_PKG_REPOSITORY").trim_end_matches('/');
        let mut parts = home.rsplit('/');
        let (name, owner) = (parts.next(), parts.next());
        format!("{}/{}", owner.unwrap_or(""), name.unwrap_or(""))
    };
    let named = std::env::var(REPOSITORY).ok();
    let named = named
        .map(|name| name.trim().trim_end_matches('/').to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(own);
    match named.contains("://") {
        true => named,
        false => format!("https://api.github.com/repos/{named}"),
    }
}

async fn ask(path: &str) -> Result<Value, String> {
    let url = format!("{}{path}", api());
    let cancel = tokio_util::sync::CancellationToken::new();
    let header = |name: &str, value: &str| (name.to_string(), value.to_string());
    let answer = crate::http::get(crate::http::Get {
        url: &url,
        headers: vec![
            header("accept", "application/vnd.github+json"),
            header("x-github-api-version", "2022-11-28"),
            header("user-agent", crate::http::OWN_UA),
        ],
        cancel: &cancel,
        timeout_ms: Some(20_000),
        first: None,
    })
    .await;
    match answer {
        Ok(answer) => serde_json::from_str(&answer.body).map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    }
}

/// "3.2" and "v3.2.0" are 3.2.0.
pub fn version(text: &str) -> Option<[u64; 3]> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let mut out = [0; 3];
    let parts: Vec<&str> = text.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    for (place, part) in out.iter_mut().zip(parts) {
        *place = part.parse().ok()?;
    }
    Some(out)
}

fn text(value: &Value, key: &str) -> String {
    js::to_string_or_empty(js::get(value, key))
}

fn short(commit: &str) -> String {
    let whole = commit.len() >= 7 && commit.bytes().all(|b| b.is_ascii_hexdigit());
    match whole {
        true => commit[..7].to_ascii_lowercase(),
        false => String::new(),
    }
}

/// The headings of a release's notes: each paragraph begins with one.
fn headings(notes: &str) -> Vec<String> {
    static HEADING: OnceLock<Regex> = OnceLock::new();
    let heading =
        HEADING.get_or_init(|| Regex::new(r"(?m)^(?:- )?\*\*([^*\n]{3,90})\*\*").expect("regex"));
    heading
        .captures_iter(notes)
        .map(|found| found[1].trim_end_matches(['.', ':']).to_string())
        .filter(|heading| !heading.starts_with("Start"))
        .take(8)
        .collect()
}

/// What `/releases/latest` says.
pub fn release(said: &Value, own: &Build) -> Option<News> {
    let number = version(&text(said, "tag_name"))?;
    let asset = said["assets"]
        .as_array()?
        .iter()
        .find(|asset| text(asset, "name") == PACKAGE)?;
    let build = Build {
        version: number.map(|part| part.to_string()).join("."),
        commit: short(&text(said, "target_commitish")),
        branch: Some(Branch::Main),
    };
    let fits = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    let name = text(said, "name");
    Some(News {
        branch: Branch::Main,
        same: build.is(own),
        unfit: match (number < FIRST, fits) {
            (true, _) => Some(Unfit::TooOld),
            (_, false) => Some(Unfit::OtherComputer),
            _ => None,
        },
        build,
        name: match name.is_empty() {
            true => text(said, "tag_name"),
            false => name,
        },
        at: text(said, "published_at"),
        link: text(said, "html_url"),
        changes: headings(&text(said, "body")),
        ahead: None,
        older: false,
        file: text(asset, "browser_download_url"),
        sha256: text(asset, "digest")
            .strip_prefix("sha256:")
            .map(str::to_ascii_lowercase),
    })
}

/// The newest commit whose tests passed, by `/actions/workflows/…/runs`.
pub fn passed(said: &Value) -> Option<String> {
    let run = said["workflow_runs"].as_array()?.first()?;
    Some(text(run, "head_sha")).filter(|commit| !short(commit).is_empty())
}

/// What `/commits` says: the one that is taken first, older ones behind it.
pub fn commits(said: &Value, own: &Build) -> Option<News> {
    let list = said.as_array()?;
    let newest = list.first()?;
    let sha = text(newest, "sha");
    let commit = short(&sha);
    let title = |commit: &Value| {
        let message = text(&commit["commit"], "message");
        message.lines().next().unwrap_or("").trim().to_string()
    };
    let ours = list
        .iter()
        .position(|commit| !own.commit.is_empty() && text(commit, "sha").starts_with(&own.commit));
    let page = text(newest, "html_url");
    let link = match (page.split_once("/commit/"), ours) {
        (Some((home, _)), Some(_)) => format!("{home}/compare/{}...{commit}", own.commit),
        _ => page,
    };
    Some(News {
        branch: Branch::Beta,
        build: Build {
            version: String::new(),
            commit: Some(commit).filter(|commit| !commit.is_empty())?,
            branch: Some(Branch::Beta),
        },
        name: title(newest),
        at: text(&newest["commit"]["committer"], "date"),
        link,
        changes: list
            .iter()
            .take(ours.unwrap_or(list.len()))
            .map(title)
            .collect(),
        ahead: ours,
        same: ours == Some(0),
        older: false,
        unfit: None,
        file: format!("{}/zipball/{sha}", api()),
        sha256: None,
    })
}

/// Asks GitHub. The error is for people.
pub async fn look(branch: Branch, own: &Build) -> Result<News, String> {
    let nothing = || "GitHub answered something else than expected".to_string();
    if branch == Branch::Main {
        let said = ask("/releases/latest").await?;
        return release(&said, own).ok_or_else(nothing);
    }
    let runs = "/actions/workflows/ci.yml/runs?branch=Beta&status=success&per_page=1";
    // (A fork may have no tests: then the newest commit.)
    let tested = ask(runs).await.ok().as_ref().and_then(passed);
    let from = tested.unwrap_or_else(|| "Beta".into());
    let said = ask(&format!("/commits?sha={from}&per_page={COMMITS}")).await?;
    let mut news = commits(&said, own).ok_or_else(nothing)?;
    if news.ahead.is_none() && !own.commit.is_empty() {
        // Further back than that, or newer. (The second page: the first one has
        // all the changes of all files with it, a megabyte of them.)
        let both = format!("{}...{}", own.commit, news.build.commit);
        let said = ask(&format!("/compare/{both}?per_page=1&page=2")).await;
        if let Ok(said) = said {
            compared(&mut news, &said);
        }
    }
    Ok(news)
}

/// What `/compare/what runs...newest` adds.
fn compared(news: &mut News, said: &Value) {
    match text(said, "status").as_str() {
        "behind" => {
            (news.older, news.ahead) = (true, Some(0));
            news.changes.clear();
        }
        "ahead" | "diverged" => {
            let ahead = said["ahead_by"].as_u64();
            news.ahead = ahead.and_then(|ahead| usize::try_from(ahead).ok());
            news.link = text(said, "html_url");
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn own(version: &str, commit: &str) -> Build {
        Build {
            version: version.into(),
            commit: commit.into(),
            branch: None,
        }
    }

    #[test]
    fn versions_as_people_write_them() {
        assert_eq!(version("3.2"), Some([3, 2, 0]));
        assert_eq!(version("v3.10.1"), Some([3, 10, 1]));
        assert!(version("3.10.0") > version("3.9.9"));
        for none in ["", "x", "3.2-beta", "1.2.3.4"] {
            assert_eq!(version(none), None, "{none}");
        }
    }

    #[test]
    fn a_release_as_github_says_it() {
        let mut said = json!({
            "tag_name": "3.3", "name": "3.3 - Spring", "published_at": "2027-03-01T10:00:00Z",
            "html_url": "https://github.com/yhymid/XFeeder/releases/tag/3.3",
            "target_commitish": "58B9EB06050c3e3176acc1aa209713069c52be50",
            "body": "Words.\r\n\r\n**Start.** Download it.\r\n\r\n**Updates from the dashboard.** More.\r\n\r\n- **A list**: too\n",
            "assets": [
                { "name": "SHA256SUMS", "digest": "sha256:00" },
                { "name": "XFeeder.zip", "digest": "sha256:CE12", "browser_download_url": "https://github.com/a.zip" },
            ],
        });
        let news = release(&said, &own("3.2.0", "58b9eb0")).unwrap();
        assert_eq!(news.build.shown(), "3.3.0 (58b9eb0)");
        assert_eq!(news.changes, ["Updates from the dashboard", "A list"]);
        assert_eq!(
            (news.file.as_str(), news.sha256.as_deref()),
            ("https://github.com/a.zip", Some("ce12"))
        );
        assert!(!news.same);
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            assert_eq!(news.unfit, None);
        }
        // The same number from Beta is another program.
        assert!(!release(&said, &own("3.3.0", "1234567")).unwrap().same);
        assert!(release(&said, &own("3.3.0", "58b9eb0")).unwrap().same);
        // One without updates would be a trap.
        said["tag_name"] = json!("3.2");
        let news = release(&said, &own("3.3.0", "1234567")).unwrap();
        assert_eq!(news.unfit, Some(Unfit::TooOld));
        said["assets"] = json!([]);
        assert_eq!(release(&said, &own("3.3.0", "1234567")), None);
    }

    #[test]
    fn beta_says_how_far_it_is_ahead() {
        let commit = |sha: &str, message: &str| {
            json!({ "sha": sha.repeat(20), "html_url": format!("https://github.com/o/r/commit/{sha}"),
                "commit": { "message": message, "committer": { "date": "2027-01-01T02:00:00Z" } } })
        };
        let said = json!([
            commit("aa", "Newest\n\nBody"),
            commit("bb", "Older"),
            commit("cc", "Ours")
        ]);
        let news = commits(&said, &own("3.2.0", "ccccccc")).unwrap();
        assert_eq!(
            (news.ahead, news.changes, news.name.as_str()),
            (
                Some(2),
                vec!["Newest".to_string(), "Older".into()],
                "Newest"
            )
        );
        assert_eq!(news.build.commit, "aaaaaaa");
        assert_eq!(
            news.link,
            "https://github.com/o/r/compare/ccccccc...aaaaaaa"
        );
        assert!(
            news.file
                .ends_with(&format!("/zipball/{}", "aa".repeat(20)))
        );
        let news = commits(&said, &own("3.2.0", "aaaaaaa")).unwrap();
        assert!(news.same && news.changes.is_empty());
        for unknown in ["ddddddd", ""] {
            let news = commits(&said, &own("3.2.0", unknown)).unwrap();
            assert_eq!((news.ahead, news.changes.len()), (None, 3));
        }
        // Somebody whose version is older than the list, and newer than all of it.
        let mut news = commits(&said, &own("3.2.0", "ddddddd")).unwrap();
        compared(&mut news, &json!({ "status": "ahead", "ahead_by": 41 }));
        assert_eq!((news.ahead, news.older), (Some(41), false));
        compared(&mut news, &json!({ "status": "behind", "ahead_by": 0 }));
        assert_eq!((news.ahead, news.older), (Some(0), true));
        assert!(news.changes.is_empty());
        assert_eq!(commits(&json!([]), &own("3.2.0", "")), None);
        let runs = json!({ "workflow_runs": [{ "head_sha": "ab".repeat(20) }] });
        assert_eq!(passed(&runs), Some("ab".repeat(20)));
        assert_eq!(passed(&json!({ "workflow_runs": [] })), None);
    }
}
