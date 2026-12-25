//! Updates of a Steam Workshop item (a mod, a map) from its page of change
//! notes; Steam has no feed for them.
//!
//! ```text
//! https://steamcommunity.com/sharedfiles/filedetails/changelog/2009463077
//! ```
//!
//! `pages.rs` leads the item's own page there (`…/filedetails/?id=…`). The
//! page lists the ten newest updates, each with its time as the paragraph's
//! id and what the author wrote, often nothing. Checked on 2026-12-23.
use std::sync::LazyLock;

use scraper::{ElementRef, Html, Selector};
use serde_json::{Value, json};

use crate::parsers::Body;

/// The item's number, when `url` is its page of change notes.
fn item(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let parts: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    match (url.host_str()?, parts.as_slice()) {
        ("steamcommunity.com", ["sharedfiles" | "workshop", "filedetails", "changelog", id])
            if id.bytes().all(|b| b.is_ascii_digit()) =>
        {
            Some(id.to_string())
        }
        _ => None,
    }
}

pub fn is_page(url: &str) -> bool {
    item(url).is_some()
}

static NAME: LazyLock<Selector> = LazyLock::new(|| Selector::parse(".workshopItemTitle").unwrap());
static GAME: LazyLock<Selector> = LazyLock::new(|| Selector::parse(".apphub_AppName").unwrap());
static UPDATE: LazyLock<Selector> = LazyLock::new(|| Selector::parse(".changeLogCtn").unwrap());
static NOTE: LazyLock<Selector> = LazyLock::new(|| Selector::parse("p[id]").unwrap());
static AUTHOR: LazyLock<Selector> = LazyLock::new(|| Selector::parse(".author a").unwrap());

/// Steam answers for an item that is gone or hidden with a page of its own.
pub fn answered(body: &Body) -> bool {
    body.text.contains("workshopItemTitle")
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let Some(id) = item(url).filter(|_| answered(body)) else {
        return Vec::new();
    };
    if crate::parsers::html_too_deep(&body.text) {
        return Vec::new();
    }
    let page = Html::parse_document(&body.text);
    let text = |found: Option<ElementRef>| {
        let text: String = found.into_iter().flat_map(|e| e.text()).collect();
        crate::js::collapse_ws(&text).trim().to_string()
    };
    let name = text(page.select(&NAME).next());
    let game = text(page.select(&GAME).next());
    if name.is_empty() {
        return Vec::new();
    }
    page.select(&UPDATE)
        .filter_map(|update| {
            let note = update.select(&NOTE).next()?;
            let time: i64 = note.attr("id")?.parse().ok()?;
            let date = chrono::DateTime::from_timestamp(time, 0)?;
            let html = note.inner_html();
            let page = format!("https://steamcommunity.com/sharedfiles/filedetails/changelog/{id}");
            Some(json!({
                "title": format!("{name} updated"),
                "link": format!("{page}#{time}"),
                "identityKey": format!("workshop:{id}:{time}"),
                "whole": true,
                "contentSnippet": crate::parsers::snippet(&html, 500),
                "contentText": crate::parsers::rich(&html),
                "isoDate": crate::text::iso(date),
                "author": text(update.select(&AUTHOR).next()),
                // The same for all, so that the key stays (`mark_shared_links`).
                "guid": page,
                "subject": game,
                "categories": [game, "Workshop"],
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://steamcommunity.com/sharedfiles/filedetails/changelog/2009463077";

    // The page of 2026-12-23, cut to what is read.
    const HTML: &str = r##"<html><body>
<div class="apphub_AppName ellipsis">RimWorld</div>
<div class="workshopItemTitle">Harmony</div>
<div class="detailBox workshopAnnouncement noFooter changeLogCtn">
  <div class="changelog headline"> Update: Dec 12 @ 8:57am </div>
  <div class="changelog author">by <a href="https://steamcommunity.com/id/brrainz">Brrainz</a></div>
  <p id="1797094663">v3.0.5<br><br>Updated for <b>RimWorld 1.7</b>, see <a href="https://steamcommunity.com/linkfilter/?u=https%3A%2F%2Fgithub.com%2Fpardeike%2FHarmony">GitHub</a>.</p>
  <div class="commentsLink changeLog"> Discuss this update in the <a href="#">discussions</a> section. </div>
</div>
<div class="detailBox workshopAnnouncement noFooter changeLogCtn">
  <div class="changelog headline"> Update: Nov 17 @ 11:31pm </div>
  <p id="1794987065"></p>
</div></body></html>"##;

    #[test]
    fn updates_of_an_item() {
        let body = Body::new(HTML.into());
        assert!(is_page(PAGE) && answered(&body));
        let updates = parse(PAGE, &body);
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0]["title"], "Harmony updated");
        assert_eq!(updates[0]["subject"], "RimWorld");
        assert_eq!(updates[0]["author"], "Brrainz");
        assert_eq!(updates[0]["isoDate"], "2026-12-12T16:57:43.000Z");
        assert_eq!(updates[0]["link"], format!("{PAGE}#1797094663"));
        assert_eq!(updates[0]["identityKey"], "workshop:2009463077:1797094663");
        assert_eq!(
            updates[0]["contentText"],
            "v3.0.5\nUpdated for RimWorld 1.7, see [GitHub](https://github.com/pardeike/Harmony)."
        );
        assert_eq!(updates[1]["contentText"], "");
        assert_eq!(updates[1]["author"], "");
        // The key stays when more than one entry has the page as its link.
        let finished = crate::parsers::finish(PAGE, updates.clone());
        assert_eq!(finished[1]["identityKey"], updates[1]["identityKey"]);
    }

    #[test]
    fn other_pages() {
        for url in [
            "https://steamcommunity.com/sharedfiles/filedetails/?id=2009463077",
            "https://steamcommunity.com/sharedfiles/filedetails/changelog/x",
            "https://example.com/sharedfiles/filedetails/changelog/1",
        ] {
            assert!(!is_page(url), "{url}");
        }
        let gone =
            Body::new("<html><body>There was a problem accessing the item.</body></html>".into());
        assert!(!answered(&gone));
        assert!(parse(PAGE, &gone).is_empty());
    }
}
