//! New versions from registries that have no feed, and the new models of a
//! Hugging Face account. Each is the registry's own JSON; `pages.rs` leads
//! the address people copy there:
//!
//! ```text
//! flathub.org/apps/ID                      flathub.org/api/v2/appstream/ID
//! aur.archlinux.org/packages/NAME          aur.archlinux.org/rpc/v5/info/NAME
//! archlinux.org/packages/extra/x86_64/NAME …/json/
//! www.npmjs.com/package/NAME               registry.npmjs.org/-/package/NAME/dist-tags
//! addons.mozilla.org/…/firefox/addon/NAME  addons.mozilla.org/api/v5/addons/addon/NAME/
//! apps.apple.com/pl/app/…/idNUMBER         itunes.apple.com/lookup?id=NUMBER&country=pl
//! open-vsx.org/extension/OWNER/NAME        open-vsx.org/api/OWNER/NAME
//! modrinth.com/mod/NAME                    api.modrinth.com/v2/project/NAME/version?limit=20
//! endoflife.date/NAME                      endoflife.date/api/v1/products/NAME/
//! huggingface.co/NAME                      huggingface.co/api/models?author=NAME&…
//! play.google.com/store/apps/details?id=…  the page itself
//! ```
//!
//! Most know only the current version: the next one is a new entry. Several
//! packages can share one request to the AUR (`info?arg[]=yay&arg[]=paru`)
//! and to Apple (`id=1,2`). All were asked on 2026-12-23. They want to know
//! who asks, so XFeeder gives its own name (`is_api` in `feed.rs`).
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Value, json};
use url::Url;

use crate::js::{self, get, path};
use crate::parsers::Body;
use crate::words::pick;

/// Entries of one answer.
const MOST: usize = 30;

#[derive(Clone, Copy, PartialEq)]
enum Registry {
    Flathub,
    Aur,
    Arch,
    Npm,
    AddOns,
    AppStore,
    OpenVsx,
    Modrinth,
    EndOfLife,
    HuggingFace,
    GooglePlay,
}

/// The registry behind an address, and the name in it.
fn registry(url: &str) -> Option<(Registry, String)> {
    let url = Url::parse(url).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let parts: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let (registry, name) = match (url.host_str()?, parts.as_slice()) {
        ("flathub.org", ["api", "v2", "appstream", id]) => (Registry::Flathub, id.to_string()),
        ("aur.archlinux.org", ["rpc", "v5", "info", ..]) => (Registry::Aur, String::new()),
        ("archlinux.org" | "www.archlinux.org", ["packages", _, _, name, "json"]) => {
            (Registry::Arch, name.to_string())
        }
        ("registry.npmjs.org", ["-", "package", name @ .., "dist-tags"]) => {
            let name = name.join("/");
            (
                Registry::Npm,
                name.replace("%2F", "/")
                    .replace("%2f", "/")
                    .replace("%40", "@"),
            )
        }
        ("addons.mozilla.org", ["api", "v5", "addons", "addon", name]) => {
            (Registry::AddOns, name.to_string())
        }
        ("itunes.apple.com", ["lookup"]) => (Registry::AppStore, String::new()),
        ("open-vsx.org", ["api", owner, name]) => (Registry::OpenVsx, format!("{owner}/{name}")),
        ("api.modrinth.com", ["v2", "project", name, "version"]) => {
            (Registry::Modrinth, name.to_string())
        }
        ("endoflife.date", ["api", "v1", "products", name]) => {
            (Registry::EndOfLife, name.to_string())
        }
        ("huggingface.co", ["api", kind @ ("models" | "datasets" | "spaces")]) => {
            (Registry::HuggingFace, kind.to_string())
        }
        ("play.google.com", ["store", "apps", "details", ..]) => {
            let id = url.query_pairs().find(|(key, _)| key == "id")?.1;
            (
                Registry::GooglePlay,
                Some(id).filter(|id| id.contains('.'))?.into_owned(),
            )
        }
        _ => return None,
    };
    Some((registry, name))
}

/// A page of Google Play in the language of the posts, unless the address
/// names one: else Google takes the one of the country the server is in.
pub fn in_language(url: &str) -> Option<String> {
    let (Registry::GooglePlay, id) = registry(url)? else {
        return None;
    };
    let given = Url::parse(url).ok()?;
    let given = |name: &str| {
        let mut pairs = given.query_pairs();
        pairs
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    let mut page = Url::parse("https://play.google.com/store/apps/details").ok()?;
    let language = given("hl").unwrap_or_else(|| pick("en", "pl").to_string());
    page.query_pairs_mut()
        .append_pair("id", &id)
        .append_pair("hl", &language)
        .extend_pairs(given("gl").map(|country| ("gl", country)));
    Some(page.to_string())
}

pub fn is_api(url: &str) -> bool {
    registry(url).is_some()
}

/// The registry knows the name (an answer without a version is no failure).
pub fn answered(url: &str, body: &Body) -> bool {
    if let Some((Registry::GooglePlay, id)) = registry(url) {
        return play_app(&id, &body.text).is_some();
    }
    let (Some((registry, _)), Some(json)) = (registry(url), &body.json) else {
        return false;
    };
    match registry {
        Registry::Aur | Registry::AppStore => get(json, "results")
            .as_array()
            .is_some_and(|found| !found.is_empty()),
        Registry::Modrinth | Registry::HuggingFace => json.is_array(),
        Registry::EndOfLife => get(json, "result").is_object(),
        _ => json.is_object() && get(json, "error").is_null(),
    }
}

/// A version, as an entry of a feed.
#[derive(Default)]
struct Version {
    /// `registry:name:version`.
    key: String,
    title: String,
    link: String,
    date: Value,
    /// What is new, as HTML.
    html: String,
    /// The same as Markdown instead.
    markdown: String,
    image: Option<String>,
    author: Option<String>,
    /// The registry, where neither the title nor the author tells it: one
    /// program is in several of them (`subject.rs`).
    place: Option<&'static str>,
    categories: Vec<String>,
}

impl Version {
    fn entry(self) -> Option<Value> {
        if self.title.trim().is_empty() || self.link.is_empty() {
            return None;
        }
        let (snippet, text) = if self.markdown.is_empty() {
            let text = crate::parsers::rich(&self.html);
            (crate::parsers::snippet(&self.html, 500), text)
        } else {
            let html = escape(&crate::md_changelog::plain(&self.markdown));
            let text = crate::text::cut_text(&self.markdown, 4000);
            (crate::parsers::snippet(&html, 500), text)
        };
        let date = self.date.as_str().and_then(|date| {
            let date = chrono::DateTime::parse_from_rfc3339(date).ok()?;
            Some(crate::text::iso(date.to_utc()))
        });
        let mut entry = json!({
            "title": self.title,
            "link": self.link,
            "whole": true,
            "contentSnippet": snippet,
            "isoDate": date,
            "enclosure": self.image,
            "author": self.author,
            // Not the key: two versions with one link would then be known by
            // `link#guid`, one alone by its key (`parsers::mark_shared_links`).
            "guid": self.link,
            "identityKey": self.key,
            "categories": self.categories,
        });
        if !text.is_empty() {
            entry["contentText"] = json!(text);
        }
        if let Some(place) = self.place {
            entry[crate::subject::FIELD] = json!(place);
        }
        Some(entry)
    }
}

fn text(value: &Value) -> String {
    js::trimmed_str(value).unwrap_or("").to_string()
}

fn some(value: &Value) -> Option<String> {
    js::trimmed_str(value).map(str::to_string)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Plain text of several lines as HTML.
fn lines(text: &str) -> String {
    escape(text).replace("\r\n", "\n").replace('\n', "<br>")
}

fn day(seconds: Option<i64>) -> Value {
    let date = seconds.and_then(|s| chrono::DateTime::from_timestamp(s, 0));
    date.map_or(Value::Null, |date| json!(crate::text::iso(date)))
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if let Some((Registry::GooglePlay, id)) = registry(url) {
        let app = play_app(&id, &body.text);
        let version = app.and_then(|app| google_play(&id, &app).entry());
        return version.into_iter().collect();
    }
    let (Some((registry, name)), Some(json)) = (registry(url), &body.json) else {
        return Vec::new();
    };
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let versions = match registry {
        Registry::Flathub => flathub(&name, json),
        Registry::Aur => list(get(json, "results")).iter().map(aur).collect(),
        Registry::Arch => vec![arch(json)],
        Registry::Npm => vec![npm(&name, json)],
        Registry::AddOns => vec![add_on(json)],
        Registry::AppStore => list(get(json, "results")).iter().map(app).collect(),
        Registry::OpenVsx => vec![open_vsx(&name, json)],
        Registry::Modrinth => list(json).iter().map(|v| modrinth(&name, v)).collect(),
        Registry::EndOfLife => end_of_life(&name, get(json, "result")),
        Registry::HuggingFace => list(json).iter().map(|m| model(&name, m)).collect(),
        Registry::GooglePlay => Vec::new(),
    };
    let entries = versions.into_iter().filter_map(Version::entry);
    entries.take(MOST).collect()
}

fn flathub(id: &str, json: &Value) -> Vec<Version> {
    let name = text(get(json, "name"));
    let releases = get(json, "releases").as_array().into_iter().flatten();
    releases
        .filter_map(|release| {
            let version = some(get(release, "version"))?;
            let seconds = get(release, "timestamp");
            let seconds = seconds.as_i64().or_else(|| seconds.as_str()?.parse().ok());
            let beta = get(release, "type").as_str() == Some("development");
            Some(Version {
                key: format!("flathub:{id}:{version}"),
                title: format!("{name} {version}"),
                link: format!("https://flathub.org/apps/{id}"),
                date: day(seconds),
                html: text(get(release, "description")),
                image: some(get(json, "icon")),
                author: some(get(json, "developer_name")),
                place: Some("Flathub"),
                categories: with(vec!["Flathub"], beta, "Pre-release"),
                ..Default::default()
            })
        })
        .collect()
}

fn with(categories: Vec<&str>, add: bool, category: &str) -> Vec<String> {
    let more = add.then_some(category).into_iter();
    categories
        .into_iter()
        .chain(more)
        .map(str::to_string)
        .collect()
}

/// `1:2.3-1` was built again without a new version when its last part is
/// not 1.
fn is_rebuild(version: &str) -> bool {
    version
        .rsplit_once('-')
        .is_some_and(|(_, build)| build != "1")
}

fn aur(package: &Value) -> Version {
    let (name, version) = (text(get(package, "Name")), text(get(package, "Version")));
    if name.is_empty() || version.is_empty() {
        return Version::default();
    }
    Version {
        key: format!("aur:{name}:{version}"),
        title: format!("{name} {version}"),
        link: format!("https://aur.archlinux.org/packages/{name}"),
        date: day(get(package, "LastModified").as_i64()),
        html: escape(&text(get(package, "Description"))),
        place: Some("AUR"),
        categories: with(vec!["AUR"], is_rebuild(&version), "Rebuild"),
        ..Default::default()
    }
}

fn arch(package: &Value) -> Version {
    let part = |key: &str| js::to_string_or_empty(get(package, key));
    let (name, repo, arch) = (part("pkgname"), part("repo"), part("arch"));
    if name.is_empty() || part("pkgver").is_empty() {
        return Version::default();
    }
    let epoch = match get(package, "epoch").as_i64() {
        Some(epoch) if epoch > 0 => format!("{epoch}:"),
        _ => String::new(),
    };
    let version = format!("{epoch}{}-{}", part("pkgver"), part("pkgrel"));
    Version {
        key: format!("arch:{repo}:{arch}:{name}:{version}"),
        title: format!("{name} {version}"),
        link: format!("https://archlinux.org/packages/{repo}/{arch}/{name}/"),
        date: get(package, "last_update").clone(),
        html: escape(&part("pkgdesc")),
        place: Some("Arch Linux"),
        categories: with(vec!["Arch Linux", &repo], is_rebuild(&version), "Rebuild"),
        ..Default::default()
    }
}

/// Only what `npm install` gives: a `canary` changes several times a day.
fn npm(name: &str, tags: &Value) -> Version {
    let version = text(get(tags, "latest"));
    if version.is_empty() {
        return Version::default();
    }
    Version {
        key: format!("npm:{name}:{version}"),
        title: format!("{name} {version}"),
        link: format!("https://www.npmjs.com/package/{name}/v/{version}"),
        date: Value::Null,
        categories: vec!["npm".into()],
        ..Default::default()
    }
}

/// Mozilla sends the links of release notes through a page of its own.
fn direct_links(html: &str) -> String {
    static OUTGOING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"href="https://[a-z0-9.-]*outgoing[a-z0-9.-]*/v1/[0-9a-f]+/([^"]+)""#)
            .expect("static regex")
    });
    let decoded = |c: &Captures| {
        let link = c[1].replace("&amp;", "&");
        let link = crate::text::percent_decode_lossy(&link);
        let link = link.replace('&', "&amp;").replace('"', "%22");
        format!(r#"href="{link}""#)
    };
    OUTGOING.replace_all(html, decoded).into_owned()
}

fn add_on(add_on: &Value) -> Version {
    // With `lang=` in the address a text, else one per language.
    let translated = |value: &Value| {
        let language = get(add_on, "default_locale").as_str().unwrap_or("en-US");
        some(value)
            .or_else(|| some(get(value, "en-US")))
            .or_else(|| some(get(value, language)))
            .unwrap_or_default()
    };
    let current = get(add_on, "current_version");
    let version = text(get(current, "version"));
    let name = translated(get(add_on, "name"));
    if name.is_empty() || version.is_empty() {
        return Version::default();
    }
    let slug = text(get(add_on, "slug"));
    Version {
        key: format!("amo:{slug}:{version}"),
        title: format!("{name} {version}"),
        link: format!("https://addons.mozilla.org/firefox/addon/{slug}/"),
        date: path(current, &["file", "created"]).clone(),
        html: direct_links(&translated(get(current, "release_notes"))),
        image: some(path(add_on, &["icons", "128"])).or_else(|| some(get(add_on, "icon_url"))),
        author: get(add_on, "authors")
            .as_array()
            .and_then(|authors| some(get(authors.first()?, "name"))),
        place: Some("Firefox"),
        categories: vec!["Firefox".into()],
        ..Default::default()
    }
}

fn app(app: &Value) -> Version {
    let (name, version) = (text(get(app, "trackName")), text(get(app, "version")));
    let Some(id) = get(app, "trackId").as_i64().filter(|_| !version.is_empty()) else {
        return Version::default();
    };
    let link = text(get(app, "trackViewUrl"));
    Version {
        key: format!("appstore:{id}:{version}"),
        title: format!("{name} {version}"),
        link: link.split('?').next().unwrap_or("").to_string(),
        date: get(app, "currentVersionReleaseDate").clone(),
        html: lines(&text(get(app, "releaseNotes"))),
        image: some(get(app, "artworkUrl512")).or_else(|| some(get(app, "artworkUrl100"))),
        author: some(get(app, "artistName")),
        place: Some("App Store"),
        categories: vec!["App Store".into()],
        ..Default::default()
    }
}

/// A numbered field of the data in Google's pages: in a list by its place,
/// or, where most fields are empty, in an object at the list's end.
fn field(list: &Value, number: usize) -> &Value {
    match list.as_array().and_then(|list| list.last()) {
        Some(Value::Object(rest)) if number >= list.as_array().map_or(0, Vec::len) => {
            rest.get(&number.to_string()).unwrap_or(&Value::Null)
        }
        _ => list.get(number - 1).unwrap_or(&Value::Null),
    }
}

/// What a page of Google Play knows about its app, from the data that the
/// page is drawn with.
fn play_app(id: &str, page: &str) -> Option<Value> {
    const START: &str = "AF_initDataCallback({key: 'ds:";
    let name = format!("[\"{id}\"]");
    let blocks = page.split(START).skip(1);
    blocks
        .filter_map(|block| {
            let (_, data) = block.split_once("data:")?;
            Some(data.split_once(", sideChannel:")?.0)
        })
        .filter(|data| data.contains(&name))
        .filter_map(|data| serde_json::from_str::<Value>(data).ok())
        .map(|mut data| data[1][2].take())
        .find(|app| field(app, 78)[0] == id)
}

/// The version that everybody gets. What testers get is shown to an account
/// that joined the test, and to nobody else.
fn google_play(id: &str, app: &Value) -> Version {
    let name = text(&field(app, 1)[0]);
    let version = text(&field(app, 141)[0][0][0]);
    let date = day(field(app, 146)[0][1][0].as_i64());
    // Chrome and Telegram have another version for every device: the day of
    // the last one has to do.
    let named = match (version.is_empty(), date.as_str()) {
        (false, _) => version.clone(),
        (true, Some(date)) => date[..10].to_string(),
        // Not out yet.
        (true, None) => return Version::default(),
    };
    // "7.3.0_49735282_49816948", the number and two builds.
    let parts = named.split('_');
    let build = |part: &&str| part.len() > 5 && part.bytes().all(|b| b.is_ascii_digit());
    let shown: Vec<&str> = parts.filter(|part| !build(part)).collect();
    let shown = match (version.is_empty(), shown.is_empty()) {
        (true, _) => {
            let day = chrono::NaiveDate::parse_from_str(&named, "%Y-%m-%d").ok();
            let day = day.map(|day| day.format(pick("%-d %B %Y", "%d.%m.%Y")).to_string());
            let day = day.unwrap_or_else(|| named.clone());
            format!("{name}: {} {day}", pick("update of", "aktualizacja z"))
        }
        (_, true) => format!("{name} {named}"),
        _ => format!("{name} {}", shown.join("_")),
    };
    Version {
        key: format!("play:{id}:{named}"),
        title: shown,
        link: format!("https://play.google.com/store/apps/details?id={id}"),
        date,
        html: text(&field(app, 145)[1][1]),
        image: some(&field(app, 96)[0][3][2]),
        author: some(&field(app, 69)[0]),
        place: Some("Google Play"),
        categories: vec!["Google Play".into()],
        ..Default::default()
    }
}

fn open_vsx(name: &str, extension: &Value) -> Version {
    let version = text(get(extension, "version"));
    if version.is_empty() {
        return Version::default();
    }
    let shown = some(get(extension, "displayName")).unwrap_or_else(|| name.to_string());
    let beta = get(extension, "preRelease") == &json!(true);
    Version {
        key: format!("openvsx:{name}:{version}"),
        title: format!("{shown} {version}"),
        link: format!("https://open-vsx.org/extension/{name}"),
        date: get(extension, "timestamp").clone(),
        html: escape(&text(get(extension, "description"))),
        author: some(get(extension, "namespaceDisplayName")),
        place: Some("Open VSX"),
        categories: with(vec!["Open VSX"], beta, "Pre-release"),
        ..Default::default()
    }
}

fn modrinth(name: &str, version: &Value) -> Version {
    let id = text(get(version, "id"));
    let strings = |key: &str| -> Vec<String> {
        let list = get(version, key).as_array();
        list.into_iter().flatten().filter_map(some).collect()
    };
    let changelog = text(get(version, "changelog"));
    let changelog: Vec<&str> = changelog.lines().collect();
    let kind = text(get(version, "version_type"));
    Version {
        key: format!("modrinth:{id}"),
        title: some(get(version, "name"))
            .or_else(|| some(get(version, "version_number")))
            .unwrap_or_default(),
        link: format!("https://modrinth.com/project/{name}/version/{id}"),
        date: get(version, "date_published").clone(),
        markdown: crate::md_changelog::markdown(&changelog, "https://modrinth.com"),
        categories: [kind]
            .into_iter()
            .filter(|kind| !kind.is_empty())
            .chain(strings("loaders"))
            .chain(strings("game_versions"))
            .collect(),
        ..Default::default()
    }
}

/// The latest version of every line that is still looked after.
fn end_of_life(name: &str, product: &Value) -> Vec<Version> {
    let shown = some(get(product, "label")).unwrap_or_else(|| name.to_string());
    let lines = get(product, "releases").as_array().into_iter().flatten();
    lines
        .filter(|line| get(line, "isMaintained") != &json!(false))
        .filter_map(|line| {
            let latest = get(line, "latest");
            let version = some(get(latest, "name")).or_else(|| some(get(line, "name")))?;
            let date = some(get(latest, "date")).or_else(|| some(get(line, "releaseDate")));
            let link = some(get(latest, "link"));
            Some(Version {
                key: format!("endoflife:{name}:{version}"),
                title: format!("{shown} {version}"),
                link: link.unwrap_or_else(|| format!("https://endoflife.date/{name}")),
                date: date.map_or(Value::Null, |date| json!(format!("{date}T00:00:00.000Z"))),
                categories: with(vec![], get(line, "isLts") == &json!(true), "LTS"),
                ..Default::default()
            })
        })
        .collect()
}

/// A model, a dataset or a space of an account.
fn model(kind: &str, model: &Value) -> Version {
    let id = text(get(model, "id"));
    if id.is_empty() || get(model, "private") == &json!(true) {
        return Version::default();
    }
    let place = match kind {
        "models" => String::new(),
        other => format!("{other}/"),
    };
    let tags: Vec<String> = get(model, "tags")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(some)
        .collect();
    let tag = |start: &str| tags.iter().find_map(|tag| tag.strip_prefix(start));
    // "base_model:quantized:Qwen/Qwen4-35B-A3B"
    let base = ["quantized", "finetune", "adapter", "merge"]
        .iter()
        .find_map(|made| Some((*made, tag(&format!("base_model:{made}:"))?)));
    let task = some(get(model, "pipeline_tag"));
    let facts = [
        task.clone(),
        tag("license:").map(str::to_string),
        base.map(|(made, from)| format!("{made} from {from}")),
    ];
    let facts: Vec<String> = facts.into_iter().flatten().map(|f| escape(&f)).collect();
    let categories = task
        .into_iter()
        .chain(base.map(|(made, _)| made.to_string()));
    let link = format!("https://huggingface.co/{place}{id}");
    Version {
        key: link.clone(),
        title: id.clone(),
        link,
        date: get(model, "createdAt").clone(),
        html: facts.join(" · "),
        place: Some("Hugging Face"),
        categories: categories.collect(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(url: &str, answer: Value) -> Vec<Value> {
        let body = Body::new(answer.to_string());
        assert!(is_api(url), "{url}");
        assert!(answered(url, &body), "{url}");
        parse(url, &body)
    }

    #[test]
    fn packages_of_arch_linux() {
        let entries = read(
            "https://aur.archlinux.org/rpc/v5/info?arg[]=yay&arg[]=paru",
            json!({ "resultcount": 2, "results": [
                { "Name": "yay", "Version": "13.1.1-1", "Description": "Yet another yogurt <3",
                  "LastModified": 1797849523, "Maintainer": "jguer" },
                { "Name": "paru", "Version": "2.1.0-2", "LastModified": 1797849523 },
            ] }),
        );
        assert_eq!(entries[0]["title"], "yay 13.1.1-1");
        assert_eq!(entries[0]["link"], "https://aur.archlinux.org/packages/yay");
        assert_eq!(entries[0]["identityKey"], "aur:yay:13.1.1-1");
        assert_eq!(entries[0]["isoDate"], "2026-12-21T10:38:43.000Z");
        assert_eq!(entries[0]["contentSnippet"], "Yet another yogurt <3");
        assert_eq!(entries[0]["subject"], "AUR");
        assert_eq!(entries[0]["categories"], json!(["AUR"]));
        assert_eq!(entries[1]["categories"], json!(["AUR", "Rebuild"]));
        let none = Body::new(json!({ "resultcount": 0, "results": [] }).to_string());
        assert!(!answered("https://aur.archlinux.org/rpc/v5/info/yy", &none));

        let mesa = read(
            "https://archlinux.org/packages/extra/x86_64/mesa/json/",
            json!({ "pkgname": "mesa", "repo": "extra", "arch": "x86_64", "pkgver": "26.3.3",
                "pkgrel": "1", "epoch": 1, "pkgdesc": "Open-source OpenGL drivers",
                "last_update": "2026-12-22T19:16:10.363Z", "packager": "heftig" }),
        );
        assert_eq!(mesa[0]["title"], "mesa 1:26.3.3-1");
        assert_eq!(
            mesa[0]["link"],
            "https://archlinux.org/packages/extra/x86_64/mesa/"
        );
        assert_eq!(mesa[0]["categories"], json!(["Arch Linux", "extra"]));
    }

    #[test]
    fn programs() {
        let discord = read(
            "https://flathub.org/api/v2/appstream/com.discordapp.Discord",
            json!({ "id": "com.discordapp.Discord", "name": "Discord", "icon": "https://dl.flathub.org/i.png",
                "releases": [
                    { "timestamp": "1797984000", "version": "1.0.177", "type": "stable", "description": "<p>Fixes.</p>" },
                    { "timestamp": 1797552000, "version": "1.0.176", "type": "development" },
                ] }),
        );
        assert_eq!(discord.len(), 2);
        assert_eq!(discord[0]["title"], "Discord 1.0.177");
        assert_eq!(
            discord[0]["identityKey"],
            "flathub:com.discordapp.Discord:1.0.177"
        );
        assert_eq!(discord[0]["contentText"], "Fixes.");
        assert_eq!(discord[0]["subject"], "Flathub");
        assert_eq!(discord[1]["isoDate"], "2026-12-18T00:00:00.000Z");
        assert_eq!(discord[1]["categories"], json!(["Flathub", "Pre-release"]));

        for (name, address) in [
            (
                "vite",
                "https://registry.npmjs.org/-/package/vite/dist-tags",
            ),
            (
                "@anthropic-ai/claude-code",
                "https://registry.npmjs.org/-/package/@anthropic-ai%2Fclaude-code/dist-tags",
            ),
            (
                "@anthropic-ai/claude-code",
                "https://registry.npmjs.org/-/package/@anthropic-ai/claude-code/dist-tags",
            ),
        ] {
            let vite = read(
                address,
                json!({ "beta": "8.5.0-beta.2", "latest": "8.4.5" }),
            );
            assert_eq!(vite[0]["title"], format!("{name} 8.4.5"));
            assert_eq!(
                vite[0]["link"],
                format!("https://www.npmjs.com/package/{name}/v/8.4.5")
            );
            assert_eq!(vite[0]["isoDate"], Value::Null);
        }

        let app = read(
            "https://itunes.apple.com/lookup?id=985746746",
            json!({ "resultCount": 1, "results": [{ "trackId": 985746746, "trackName": "Discord - Talk",
                "version": "359.1", "currentVersionReleaseDate": "2026-12-20T22:26:51Z",
                "releaseNotes": "Better & faster.\nBug fixes.", "artistName": "Discord, Inc.",
                "trackViewUrl": "https://apps.apple.com/us/app/discord/id985746746?uo=4" }] }),
        );
        assert_eq!(app[0]["title"], "Discord - Talk 359.1");
        assert_eq!(app[0]["contentText"], "Better & faster.\nBug fixes.");
        assert_eq!(
            app[0]["link"],
            "https://apps.apple.com/us/app/discord/id985746746"
        );

        let analyzer = read(
            "https://open-vsx.org/api/rust-lang/rust-analyzer",
            json!({ "displayName": "rust-analyzer", "version": "0.4.3164", "preRelease": true,
                "timestamp": "2026-12-23T00:48:10.689584Z", "description": "Rust language support" }),
        );
        assert_eq!(analyzer[0]["title"], "rust-analyzer 0.4.3164");
        assert_eq!(
            analyzer[0]["categories"],
            json!(["Open VSX", "Pre-release"])
        );
    }

    #[test]
    fn a_firefox_add_on() {
        let notes = r#"<ul><li><a href="https://prod.outgoing.prod.webservices.mozgcp.net/v1/94d2/https%3A//github.com/gorhill/uBlock/commit/0fd4?a=1%26b=2" rel="nofollow">Add <code>x</code></a></li></ul>"#;
        let answer = json!({ "slug": "ublock-origin", "default_locale": "en-US",
            "name": { "en-US": "uBlock Origin", "pl": "uBlock" }, "authors": [{ "name": "Raymond Hill" }],
            "icons": { "128": "https://addons.mozilla.org/user-media/addon_icons/607/607454-128.png" },
            "current_version": { "version": "1.78.0", "release_notes": { "en-US": notes },
                                 "file": { "created": "2026-12-20T23:19:15Z" } } });
        let entries = read(
            "https://addons.mozilla.org/api/v5/addons/addon/ublock-origin/",
            answer,
        );
        assert_eq!(entries[0]["title"], "uBlock Origin 1.78.0");
        assert_eq!(
            entries[0]["contentText"],
            "• [Add x](https://github.com/gorhill/uBlock/commit/0fd4?a=1&b=2)"
        );
        // Asked for one language; no notes.
        let answer = json!({ "slug": "x", "name": "X", "current_version": { "version": "2", "release_notes": null } });
        let entries = read(
            "https://addons.mozilla.org/api/v5/addons/addon/x/?lang=pl",
            answer,
        );
        assert_eq!(entries[0]["title"], "X 2");
        assert_eq!(entries[0]["contentText"], Value::Null);
    }

    /// A page of Google Play, with `fields` by their numbers: in a list, or,
    /// `sparse`, those after the hundredth in an object at its end.
    fn store_page(id: &str, fields: &[(usize, Value)], sparse: bool) -> Body {
        let mut app = vec![Value::Null; if sparse { 103 } else { 150 }];
        let mut rest = serde_json::Map::new();
        for (number, value) in fields {
            match app.get_mut(number - 1) {
                Some(place) => *place = value.clone(),
                None => {
                    rest.insert(number.to_string(), value.clone());
                }
            }
        }
        app[77] = json!([id]);
        if sparse {
            app.push(Value::Object(rest));
        }
        let block = |key: &str, data: Value| {
            format!(
                "<script nonce=\"x\">AF_initDataCallback({{key: '{key}', hash: '8', data:{data}, sideChannel: {{}}}});</script>"
            )
        };
        let other = json!([null, [null, [["Another app"], ["com.another"]], [id]]]);
        Body::new(format!(
            "<!doctype html><html><body><h1>App</h1>{}{}</body></html>",
            block("ds:3", other),
            block("ds:5", json!([null, [null, null, app]]))
        ))
    }

    #[test]
    fn apps_of_google_play() {
        let url = "https://play.google.com/store/apps/details?id=com.discord&pcampaignid=web_share";
        let icon = json!([[
            null,
            2,
            [512, 512],
            [null, null, "https://play-lh.googleusercontent.com/w2Dd"]
        ]]);
        let fields = |version: Value| {
            vec![
                (1, json!(["Discord – rozmawiaj i graj"])),
                (69, json!(["Discord Inc.", null])),
                (96, icon.clone()),
                (141, json!([[[version]], [[[36]], [[[24, "7.0"]]]]])),
                (
                    145,
                    json!([null, [null, "- Better &amp; faster<br>- Fixes"]]),
                ),
                (146, json!([["19 gru 2026", [1797709548, 886000000]]])),
            ]
        };
        let read = |body: &Body| {
            assert!(is_api(url) && answered(url, body));
            parse(url, body)
        };
        for sparse in [false, true] {
            let discord = read(&store_page(
                "com.discord",
                &fields(json!("359.24 - Stable")),
                sparse,
            ));
            assert_eq!(
                discord,
                [json!({
                    "title": "Discord – rozmawiaj i graj 359.24 - Stable",
                    "link": "https://play.google.com/store/apps/details?id=com.discord",
                    "whole": true,
                    "contentSnippet": "- Better & faster\n- Fixes",
                    "contentText": "• Better & faster\n• Fixes",
                    "isoDate": "2026-12-19T19:45:48.000Z",
                    "enclosure": "https://play-lh.googleusercontent.com/w2Dd",
                    "author": "Discord Inc.",
                    "guid": "https://play.google.com/store/apps/details?id=com.discord",
                    "identityKey": "play:com.discord:359.24 - Stable",
                    "categories": ["Google Play"],
                    "subject": "Google Play",
                })]
            );
        }
        // The builds behind a version are not for reading.
        let build = store_page(
            "com.discord",
            &fields(json!("7.3.0_49735282_49816948")),
            true,
        );
        let build = &read(&build)[0];
        assert_eq!(build["title"], "Discord – rozmawiaj i graj 7.3.0");
        assert_eq!(
            build["identityKey"],
            "play:com.discord:7.3.0_49735282_49816948"
        );
        // "Varies with device": the day of the update has to do.
        let varies = &read(&store_page("com.discord", &fields(Value::Null), false))[0];
        assert_eq!(
            varies["title"],
            "Discord – rozmawiaj i graj: update of 19 December 2026"
        );
        assert_eq!(varies["identityKey"], "play:com.discord:2026-12-19");
        // Not out yet: known, and nothing to say.
        let soon = store_page("com.discord", &fields(Value::Null)[..2], false);
        assert!(read(&soon).is_empty());
        // Another page, and one of another app.
        let other = store_page("com.other", &fields(json!("1")), false);
        assert!(!answered(url, &other) && parse(url, &other).is_empty());
        assert!(!answered(url, &Body::new("<html>Sign in</html>".into())));
    }

    #[test]
    fn google_play_is_asked_in_the_language_of_the_posts() {
        let page = "https://play.google.com/store/apps/details";
        for (address, asked) in [
            ("?id=com.discord", "?id=com.discord&hl=en"),
            (
                "?pcampaignid=web_share&id=com.discord&gl=PL",
                "?id=com.discord&hl=en&gl=PL",
            ),
            (
                "/Discord_Talk?id=com.discord&hl=de",
                "?id=com.discord&hl=de",
            ),
        ] {
            assert_eq!(
                in_language(&format!("{page}{address}")),
                Some(format!("{page}{asked}"))
            );
        }
        crate::words::in_polish(|| {
            assert_eq!(
                in_language(&format!("{page}?id=com.discord")),
                Some(format!("{page}?id=com.discord&hl=pl"))
            );
        });
        for other in [
            "https://play.google.com/store/apps/dev?id=5700313618786177705",
            "https://play.google.com/store/apps/details",
            "https://aur.archlinux.org/rpc/v5/info/yay",
        ] {
            assert_eq!(in_language(other), None, "{other}");
        }
    }

    #[test]
    fn mods_products_and_models() {
        let sodium = read(
            "https://api.modrinth.com/v2/project/sodium/version?limit=20",
            json!([{ "id": "Q5eO2uNw", "name": "Sodium 0.9.4 for Fabric 26.4", "version_number": "mc26.4-0.9.4-fabric",
                "changelog": "See our changelogs.\n\n- Updated to **26.4**\n- Better", "date_published": "2026-12-08T17:00:48.347208Z",
                "version_type": "release", "loaders": ["fabric"], "game_versions": ["26.4", "26.4.1"] }]),
        );
        assert_eq!(sodium[0]["title"], "Sodium 0.9.4 for Fabric 26.4");
        assert_eq!(
            sodium[0]["contentText"],
            "See our changelogs.\n\n- Updated to **26.4**\n- Better"
        );
        assert_eq!(
            sodium[0]["contentSnippet"],
            "See our changelogs. Updated to 26.4 Better"
        );
        assert_eq!(
            sodium[0]["categories"],
            json!(["release", "fabric", "26.4", "26.4.1"])
        );

        let linux = read(
            "https://endoflife.date/api/v1/products/linux/",
            json!({ "result": { "name": "linux", "label": "Linux Kernel", "releases": [
                { "name": "7.4", "isMaintained": true, "releaseDate": "2026-12-20",
                  "latest": { "name": "7.4", "date": "2026-12-20", "link": "https://kernelnewbies.org/Linux_7.4" } },
                { "name": "7.3", "isLts": true, "isMaintained": true, "latest": { "name": "7.3.10", "date": "2026-12-19", "link": null } },
                { "name": "7.2", "isMaintained": false, "latest": { "name": "7.2.15", "date": "2026-11-01" } },
            ] } }),
        );
        assert_eq!(linux.len(), 2);
        assert_eq!(linux[0]["title"], "Linux Kernel 7.4");
        assert_eq!(linux[1]["identityKey"], "endoflife:linux:7.3.10");
        assert_eq!(linux[1]["link"], "https://endoflife.date/linux");
        assert_eq!(linux[1]["isoDate"], "2026-12-19T00:00:00.000Z");
        assert_eq!(linux[1]["categories"], json!(["LTS"]));

        let models = "https://huggingface.co/api/models?author=Qwen&sort=createdAt&direction=-1";
        let qwen = read(
            models,
            json!([
                { "id": "Qwen/Qwen4-35B-A3B-FP8", "pipeline_tag": "image-text-to-text", "createdAt": "2026-12-03T02:46:44.000Z",
                  "tags": ["transformers", "base_model:Qwen/Qwen4-35B-A3B", "base_model:quantized:Qwen/Qwen4-35B-A3B", "license:apache-2.0"] },
                { "id": "Qwen/Secret", "private": true },
            ]),
        );
        assert_eq!(qwen.len(), 1);
        assert_eq!(
            qwen[0]["link"],
            "https://huggingface.co/Qwen/Qwen4-35B-A3B-FP8"
        );
        assert_eq!(
            qwen[0]["contentText"],
            "image-text-to-text · apache-2.0 · quantized from Qwen/Qwen4-35B-A3B"
        );
        assert_eq!(
            qwen[0]["categories"],
            json!(["image-text-to-text", "quantized"])
        );
        // An account without a model answered all the same.
        assert!(read(models, json!([])).is_empty());
        let refused = Body::new(json!({ "error": "Invalid username" }).to_string());
        assert!(!answered(models, &refused));
    }

    #[test]
    fn a_version_is_known_by_one_key_however_many_there_are() {
        let url = "https://flathub.org/api/v2/appstream/a.b.C";
        let release = |v: &str| json!({ "version": v, "timestamp": "1797984000" });
        let key = |releases: Vec<Value>| {
            let entries = read(url, json!({ "name": "C", "releases": releases }));
            let entries = crate::parsers::finish(url, entries);
            crate::text::entry_identity(entries.last().unwrap(), false)
        };
        assert_eq!(key(vec![release("1")]), "flathub:a.b.C:1");
        assert_eq!(key(vec![release("2"), release("1")]), "flathub:a.b.C:1");
    }

    #[test]
    fn other_addresses() {
        for url in [
            "https://flathub.org/api/v2/feed/new",
            "https://archlinux.org/packages/extra/x86_64/mesa/",
            "https://registry.npmjs.org/vite",
            "https://huggingface.co/blog/feed.xml",
            "https://endoflife.date/api/linux.json",
            "http://flathub.org/api/v2/appstream/x",
            "https://example.com/api/v2/appstream/x",
        ] {
            assert!(!is_api(url), "{url}");
        }
    }
}
