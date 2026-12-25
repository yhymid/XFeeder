//! Wuthering Waves news (Kuro Games) from the article list behind the
//! official site.
//!
//! ```text
//! https://hw-media-cdn-mingchao.kurogame.com/akiwebsite/website2.0/json/G152/en/ArticleMenu.json
//! ```
//!
//! The site has no RSS. Its news page reads one JSON array: the whole
//! archive (about 1000 articles, 230 KB), ordered by `sortingMark` with
//! pinned posts (`top: 1`, an FAQ from 2025) first, not by date. An article
//! has `articleId`, `articleTitle`, `startTime` ("2026-12-18 11:05:00",
//! without a zone: the publisher's UTC+8, like every time Kuro writes),
//! `suggestCover` (mostly empty) and only the first 20 characters of its
//! text (`articleContent`), so a post is the title and the link. The whole
//! text is in `…/G152/en/article/<articleId>.json`, which `FullText` takes.
//! The newest articles by date are kept. The page of an article is
//! `wutheringwaves.kurogames.com/<lang>/main/news/detail/<articleId>`.
use chrono::{Duration, NaiveDateTime};
use serde_json::{Value, json};

use crate::js::{self, get};
use crate::parsers::Body;

/// Articles kept from the archive, newest first.
const KEEP: usize = 30;

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.host_str() == Some("hw-media-cdn-mingchao.kurogame.com")
            && u.path().ends_with("/ArticleMenu.json")
            && u.path().contains("/json/G152/")
    })
}

/// The language folder of the list (`…/G152/en/ArticleMenu.json` → "en").
fn language(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| {
            let parts: Vec<&str> = u.path_segments()?.collect();
            let at = parts.iter().position(|p| *p == "G152")?;
            parts.get(at + 1).map(|l| l.to_string())
        })
        .filter(|l| !l.is_empty() && *l != "ArticleMenu.json")
        .unwrap_or_else(|| "en".to_string())
}

/// "2026-12-18 11:05:00" at UTC+8 → UTC.
fn start_time(text: &str) -> Option<String> {
    let local = NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%d %H:%M:%S").ok()?;
    let time = local.checked_sub_signed(Duration::hours(8))?;
    Some(crate::text::iso(time.and_utc()))
}

fn category(title: &str) -> &'static str {
    let lower = title.to_ascii_lowercase();
    if lower.contains("patch notes") {
        "Patch notes"
    } else if lower.contains("maintenance") {
        "Maintenance"
    } else {
        "News"
    }
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(list) = body.json.as_ref().and_then(Value::as_array) else {
        return Vec::new();
    };
    let lang = language(url);
    let folder = url.split_once("ArticleMenu.json").map_or(url, |(f, _)| f);
    let mut articles: Vec<(String, Value)> = list
        .iter()
        .filter_map(|article| {
            let id = js::to_string_or_empty(get(article, "articleId"));
            let id = id.trim();
            let title = js::trimmed_str(get(article, "articleTitle"))?;
            if id.is_empty() {
                return None;
            }
            let date = js::trimmed_str(get(article, "startTime")).and_then(start_time)?;
            let link = format!("https://wutheringwaves.kurogames.com/{lang}/main/news/detail/{id}");
            let about = js::trimmed_str(get(article, "articleDesc")).unwrap_or_default();
            let cover =
                js::trimmed_str(get(article, "suggestCover")).filter(|c| c.starts_with("https://"));
            Some((
                date.clone(),
                json!({
                    "title": title,
                    "link": link,
                    "identityKey": format!("kuro:G152:{id}"),
                    "whole": format!("{folder}article/{id}.json#articleContent"),
                    "contentSnippet": crate::parsers::snippet(about, 500),
                    "contentText": crate::parsers::rich(about),
                    "isoDate": date,
                    "enclosure": cover,
                    "author": "Wuthering Waves",
                    "guid": link,
                    "categories": [category(title)],
                }),
            ))
        })
        .collect();
    articles.sort_by(|a, b| b.0.cmp(&a.0));
    articles.truncate(KEEP);
    articles.into_iter().map(|(_, a)| a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: &str = "https://hw-media-cdn-mingchao.kurogame.com/akiwebsite/website2.0/json/G152/en/ArticleMenu.json";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    fn article(id: i64, title: &str, start: &str, mark: i64, top: i64) -> Value {
        json!({ "articleContent": "<div><img style=\"dis", "articleDesc": "", "articleId": id,
            "articleTitle": title, "articleType": 58, "createTime": start, "sortingMark": mark,
            "startTime": start, "suggestCover": "", "top": top })
    }

    // The shape of 18.12.2026 (pinned first, then by sortingMark).
    fn menu() -> Value {
        json!([
            article(1858, "FAQ – PlayStation®5", "2025-01-06 20:42:42", 0, 1),
            article(
                5964,
                "Profile Reveal | Crimson Ravine—Anna",
                "2026-12-18 11:05:00",
                2,
                0
            ),
            article(
                5930,
                "Wuthering Waves Version 4.0 Update Maintenance Notice",
                "2026-12-15 10:00:00",
                6,
                0
            ),
            article(
                5783,
                "Patch Notes for Version 3.8: Lilies in a Dying Dream",
                "2026-11-12 10:00:00",
                21,
                0
            ),
            article(
                5615,
                "Version 3.7 Story Cinematics Wallpaper",
                "2026-10-13 12:30:00",
                65,
                0
            ),
        ])
    }

    #[test]
    fn a_time_past_all_times_is_none() {
        assert_eq!(
            start_time("2026-12-16 07:00:00").as_deref(),
            Some("2026-12-15T23:00:00.000Z")
        );
        assert_eq!(start_time("-262143-01-01 00:00:00"), None);
    }

    #[test]
    fn reads_the_newest_articles_by_date() {
        let items = parse(EN, &body(menu()));
        let titles: Vec<&str> = items.iter().map(|i| i["title"].as_str().unwrap()).collect();
        assert_eq!(
            titles,
            [
                "Profile Reveal | Crimson Ravine—Anna",
                "Wuthering Waves Version 4.0 Update Maintenance Notice",
                "Patch Notes for Version 3.8: Lilies in a Dying Dream",
                "Version 3.7 Story Cinematics Wallpaper",
                "FAQ – PlayStation®5",
            ]
        );
        let first = &items[0];
        assert_eq!(
            first["link"],
            "https://wutheringwaves.kurogames.com/en/main/news/detail/5964"
        );
        assert_eq!(first["identityKey"], "kuro:G152:5964");
        // 11:05 at UTC+8.
        assert_eq!(first["isoDate"], "2026-12-18T03:05:00.000Z");
        assert_eq!(first["categories"], json!(["News"]));
        assert_eq!(items[1]["categories"], json!(["Maintenance"]));
        assert_eq!(items[2]["categories"], json!(["Patch notes"]));
        assert_eq!(first["enclosure"], Value::Null);
        assert_eq!(
            first["whole"],
            "https://hw-media-cdn-mingchao.kurogame.com/akiwebsite/website2.0/json/G152/en/article/5964.json#articleContent"
        );
    }

    #[test]
    fn keeps_thirty_and_links_the_list_language() {
        let many: Vec<Value> = (0..40)
            .map(|i| {
                article(
                    6000 + i,
                    &format!("News {i}"),
                    &format!("2026-12-{:02} 10:00:00", 1 + i % 28),
                    i,
                    0,
                )
            })
            .collect();
        assert_eq!(parse(EN, &body(json!(many))).len(), 30);
        let ja = EN.replace("/en/", "/ja/");
        assert_eq!(
            parse(&ja, &body(menu()))[0]["link"],
            "https://wutheringwaves.kurogames.com/ja/main/news/detail/5964"
        );
    }

    #[test]
    fn only_its_own_list() {
        assert!(is_api(EN));
        assert!(!is_api(
            "https://hw-media-cdn-mingchao.kurogame.com/akiwebsite/website2.0/json/G152/en/article/5964.json"
        ));
        assert!(!is_api("https://example.com/json/G152/en/ArticleMenu.json"));
        assert!(parse("https://example.com/feed.json", &body(menu())).is_empty());
    }
}
