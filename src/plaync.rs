//! NC community boards (plaync) from their public API, e.g. AION 2:
//!
//! ```text
//! https://api-global-community.plaync.com/aion2_global/board/notice_en/article/search/moreArticle?isVote=true&moreSize=18&moreDirection=BEFORE&previousArticleId=0
//! ```
//!
//! The game sites are JavaScript apps with no news in their HTML; their
//! board pages read this list (`{ "contentList": [...], "hasMore" }`,
//! newest first). For AION 2, `notice_en` is the English announcements and
//! `update_en` the patch notes (`_de`, `_fr`, `_es`, `_pt`: the other
//! languages). An article's page comes from its board's `boardUrlPattern`
//! (`…/board/notice/view?articleId={articleId}`); the patch-note boards
//! write `{lang}-{country}` there, filled in as the announcement boards of
//! the same language write it (`en-us`, `de-de`, `fr-fr`, `es-es`, `pt-br`).
//! The tag at the start of a title (`[Notice]`, `[Event]`) and the board's
//! name are the categories. The list has the first 200 characters of a text;
//! all of it is at `/aion2_global/board/update_en/article/<id>`, which
//! `FullText` takes.
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

const HOST: &str = "api-global-community.plaync.com";

/// The board's service and name (`aion2_global`, `notice_en`) of a list URL.
fn board_of(url: &str) -> Option<(String, String)> {
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https" || u.host_str() != Some(HOST) {
        return None;
    }
    let parts: Vec<&str> = u.path().trim_end_matches('/').split('/').collect();
    match parts.as_slice() {
        [
            "",
            service,
            "board",
            board,
            "article",
            "search",
            "moreArticle",
        ] if !service.is_empty() && !board.is_empty() => {
            Some(((*service).to_string(), (*board).to_string()))
        }
        _ => None,
    }
}

pub fn is_api(url: &str) -> bool {
    board_of(url).is_some()
}

/// The API answered with a list (maybe empty).
pub fn answered(body: &Body) -> bool {
    body.json
        .as_ref()
        .is_some_and(|json| get(json, "contentList").is_array())
}

/// `{lang}-{country}` of a board's language, as the announcement boards of
/// that language write it in their own links.
fn locale(board: &str) -> &'static str {
    match board.rsplit_once('_').map(|(_, language)| language) {
        Some("de") => "de-de",
        Some("fr") => "fr-fr",
        Some("es") => "es-es",
        Some("pt") => "pt-br",
        _ => "en-us",
    }
}

/// An article's page from its board's link pattern.
fn page(board: &Value, id: &str, fallback_board: &str) -> Option<String> {
    let pattern = js::trimmed_str(get(board, "boardUrlPattern"))?;
    let alias = js::trimmed_str(get(board, "boardAlias")).unwrap_or(fallback_board);
    let (language, country) = locale(alias).split_once('-')?;
    let link = pattern
        .replace("{articleId}", id)
        .replace("{lang}", language)
        .replace("{country}", country);
    let parsed = url::Url::parse(&link).ok()?;
    (matches!(parsed.scheme(), "http" | "https") && !link.contains('{')).then_some(link)
}

fn http_url(value: &Value) -> Option<&str> {
    let text = js::trimmed_str(value)?;
    let url = url::Url::parse(text).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(text)
}

/// "team.Here are", "[1][2]": a space between them.
fn unglued(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let (mut before, mut last) = (' ', ' ');
    for c in text.chars() {
        let ends = last == ']'
            || matches!(last, '.' | '!' | '?' | ',')
                && (before.is_lowercase() || before.is_ascii_digit());
        if ends && (c.is_uppercase() || c == '[') {
            out.push(' ');
        }
        out.push(c);
        (before, last) = (last, c);
    }
    out
}

/// The summary as plain text: entities decoded, zero-width spaces out.
/// The list cuts summaries (at 200 characters), sometimes inside an
/// entity, and runs paragraphs together ("team.Here are"): a cut entity
/// is dropped and a sentence end followed by a capital gets its space
/// (not after a capital: "U.S.").
fn summary(value: &Value) -> String {
    const CUT: usize = 200;
    let raw = js::to_string_or_empty(value);
    let cut = raw.chars().count() >= CUT;
    let raw = match raw.rfind('&') {
        Some(at) if !raw[at..].contains(';') => &raw[..at],
        _ => raw.as_str(),
    };
    let text = crate::text::html_to_text(raw).replace('\u{200b}', "");
    let text = js::collapse_ws(&unglued(&text)).trim().to_string();
    if cut && !text.is_empty() {
        format!("{text}…")
    } else {
        text
    }
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let Some((service, board_name)) = board_of(url) else {
        return Vec::new();
    };
    let Some(json) = &body.json else {
        return Vec::new();
    };
    let mut entries: Vec<(String, Value)> = get(json, "contentList")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|article| {
            let id = js::trimmed_str(get(article, "id"))?;
            let title = js::collapse_ws(js::trimmed_str(get(article, "title"))?);
            let title = title.trim();
            let board = [
                get(article, "categoryBoard"),
                path(article, &["rootBoard", "board"]),
            ]
            .into_iter()
            .find(|b| get(b, "boardUrlPattern").is_string())?;
            let link = page(board, id, &board_name)?;
            let date = js::trimmed_str(path(article, &["timestamps", "postedAt"]))
                .or_else(|| js::trimmed_str(path(article, &["timestamps", "publishedAt"])))
                .map(str::to_string);
            let mut categories: Vec<String> = Vec::new();
            if let Some(tag) = title
                .strip_prefix('[')
                .and_then(|rest| rest.split_once(']'))
                .map(|(tag, _)| tag.trim())
                .filter(|tag| !tag.is_empty() && tag.len() <= 40)
            {
                categories.push(tag.to_string());
            }
            if let Some(name) = js::trimmed_str(get(board, "boardName"))
                && !categories.iter().any(|c| c == name)
            {
                categories.push(name.to_string());
            }
            let entry = json!({
                "title": title,
                "link": link,
                "identityKey": format!("plaync:{service}:{id}"),
                "whole": format!(
                    "https://{HOST}/{service}/board/{board_name}/article/{id}#article/content/content"
                ),
                "contentSnippet": summary(get(article, "summary")),
                "isoDate": date,
                "enclosure": http_url(get(article, "thumbnailUrl")),
                "guid": id,
                "categories": categories,
            });
            Some((date.unwrap_or_default(), entry))
        })
        .collect();
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    entries.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTICES: &str = "https://api-global-community.plaync.com/aion2_global/board/notice_en/article/search/moreArticle?isVote=true&moreSize=18&moreDirection=BEFORE&previousArticleId=0";
    const UPDATES: &str = "https://api-global-community.plaync.com/aion2_global/board/update_de/article/search/moreArticle?moreSize=5";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    fn board(alias: &str, name: &str, pattern: &str) -> Value {
        json!({ "boardAlias": alias, "boardName": name, "boardUrlPattern": pattern })
    }

    // Shaped like the answers of 19.12.2026 (shortened).
    fn answer() -> Value {
        let notices = board(
            "notice_en",
            "Announcements",
            "https://aion2.plaync.com/en-us/board/notice/view?articleId={articleId}",
        );
        json!({ "contentList": [
            { "id": "6b234fa04f7301fce2724ad1", "title": "Account Restrictions | December 17",
              "summary": "Hello Daevas!&nbsp;We &amp; you.\u{200b}",
              "thumbnailUrl": null, "categoryBoard": notices,
              "timestamps": { "postedAt": "2026-12-17T10:00:00.001Z" } },
            { "id": "6b25135b67990ceee566b990", "title": "[Notice]  December 23 (Wed) Update Preview",
              "summary": "Hello Daevas! This is the AION 2 team.",
              "thumbnailUrl": "https://fizz-download.playnccdn.com/lg/file/AION/download_thumbnail/1a",
              "categoryBoard": notices, "rootBoard": { "board": notices },
              "timestamps": { "postedAt": "2026-12-18T20:00:00.001Z", "publishedAt": "2026-12-18T20:00:00.001Z" } },
            { "title": "no id", "categoryBoard": notices },
            { "id": "x", "title": "no board", "categoryBoard": null, "rootBoard": { "board": null } }
        ], "hasMore": true, "searchCount": 0 })
    }

    #[test]
    fn announcements() {
        let items = parse(NOTICES, &body(answer()));
        assert_eq!(items.len(), 2);
        let first = &items[0];
        assert_eq!(first["title"], "[Notice] December 23 (Wed) Update Preview");
        assert_eq!(
            first["link"],
            "https://aion2.plaync.com/en-us/board/notice/view?articleId=6b25135b67990ceee566b990"
        );
        assert_eq!(
            first["identityKey"],
            "plaync:aion2_global:6b25135b67990ceee566b990"
        );
        assert_eq!(first["isoDate"], "2026-12-18T20:00:00.001Z");
        assert_eq!(first["categories"], json!(["Notice", "Announcements"]));
        assert_eq!(
            first["whole"],
            "https://api-global-community.plaync.com/aion2_global/board/notice_en/article/6b25135b67990ceee566b990#article/content/content"
        );
        assert_eq!(
            first["enclosure"],
            "https://fizz-download.playnccdn.com/lg/file/AION/download_thumbnail/1a"
        );
        assert_eq!(items[1]["contentSnippet"], "Hello Daevas! We & you.");
        assert_eq!(
            summary(&json!(
                "Hey, Daevas,To keep it fair.Here are [Content &amp; Systems]New Class [Other &am"
            )),
            "Hey, Daevas, To keep it fair. Here are [Content & Systems] New Class [Other"
        );
        let long = format!("{}Tra", "word ".repeat(40));
        assert_eq!(summary(&json!(long)), format!("{}Tra…", "word ".repeat(40)));
        assert_eq!(
            summary(&json!("Version 1.2.Patch v3.x, 1,000 U.S.Army")),
            "Version 1.2. Patch v3.x, 1,000 U.S.Army"
        );
        assert_eq!(items[1]["categories"], json!(["Announcements"]));
        assert!(items[1]["enclosure"].is_null());
        assert!(answered(&body(answer())));
        assert!(answered(&body(
            json!({ "contentList": [], "hasMore": false })
        )));
        assert!(!answered(&body(json!({ "error": "x" }))));
    }

    #[test]
    fn patch_notes_get_the_language_of_their_board() {
        let updates = board(
            "update_de",
            "Updates",
            "https://aion2.plaync.com/{lang}-{country}/board/update/view?articleId={articleId}",
        );
        let answer = json!({ "contentList": [
            { "id": "6b2", "title": "[Hinweis] Patch Notes", "categoryBoard": updates,
              "timestamps": { "postedAt": "2026-12-16T08:00:00.001Z" } }] });
        let items = parse(UPDATES, &body(answer));
        assert_eq!(
            items[0]["link"],
            "https://aion2.plaync.com/de-de/board/update/view?articleId=6b2"
        );
        assert_eq!(locale("notice_pt"), "pt-br");
        assert_eq!(locale("update_en"), "en-us");
        assert_eq!(locale("weird"), "en-us");
    }

    #[test]
    fn only_board_lists() {
        assert!(is_api(NOTICES));
        assert!(is_api(UPDATES));
        assert!(!is_api(
            "https://api-global-community.plaync.com/aion2_global/board/notice_en/noticeArticle"
        ));
        assert!(!is_api("https://aion2.plaync.com/en-us/board/notice/list"));
        assert!(!is_api(
            "http://api-global-community.plaync.com/aion2_global/board/notice_en/article/search/moreArticle"
        ));
        assert!(parse("https://example.com/feed", &body(answer())).is_empty());
    }
}
