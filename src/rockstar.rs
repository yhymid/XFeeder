//! Rockstar Games Newswire (Grand Theft Auto VI, GTA Online, Red Dead
//! Online, …) from the GraphQL API behind www.rockstargames.com/newswire.
//!
//! The Newswire is a JavaScript app without RSS. Its list comes from
//! `graph.rockstargames.com`, which also answers a GET with the query in the
//! URL (checked on 18.12.2026), so a feed URL is the query, URL-encoded:
//!
//! ```text
//! https://graph.rockstargames.com/?query={posts(page:1,locale:"en_us",limit:10,tagId:702){results{id_hash url title created primary_tags{name} secondary_tags{name}}}}
//! ```
//!
//! `tagId` keeps one game: 666 Grand Theft Auto VI, 702 GTA Online,
//! 736 Red Dead Online, 591 Grand Theft Auto V, 40 Red Dead Redemption;
//! without it every post is listed. A post has `id_hash`, `url` (a path on
//! www.rockstargames.com), `title`, `created` and its tags. `created`
//! ("12/10/26, 3:00 PM", with a narrow no-break space before PM) has no zone
//! and is UTC: the posts read 2:00 PM until the US clocks went back on
//! 1.11.2026 and 3:00 PM after it, one New York hour (10:00) written in UTC.
//! The list starts with a pinned post, so the entries are sorted by date.
//! The answer has no text and no image: a post is its title, link and tags.
//! An unknown field makes the whole answer an error (`data: null`).
use chrono::NaiveDateTime;
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

const SITE: &str = "https://www.rockstargames.com";

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.host_str() == Some("graph.rockstargames.com")
            && u.query_pairs()
                .any(|(k, v)| k == "query" && v.contains("posts"))
    })
}

/// The API answered with a list: no posts is an empty feed.
pub fn answered(body: &Body) -> bool {
    body.json
        .as_ref()
        .is_some_and(|json| path(json, &["data", "posts", "results"]).is_array())
}

/// "12/10/26, 3:00 PM" (UTC) → ISO.
fn created(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let time = NaiveDateTime::parse_from_str(&text, "%m/%d/%y, %I:%M %p").ok()?;
    Some(crate::text::iso(time.and_utc()))
}

fn tag_names(post: &Value) -> Vec<String> {
    ["primary_tags", "secondary_tags"]
        .iter()
        .flat_map(|key| get(post, key).as_array().into_iter().flatten())
        .filter_map(|tag| js::trimmed_str(get(tag, "name")).map(str::to_string))
        .fold(Vec::new(), |mut names, name| {
            if !names.contains(&name) {
                names.push(name);
            }
            names
        })
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(json) = &body.json else {
        return Vec::new();
    };
    let mut posts: Vec<(String, Value)> = path(json, &["data", "posts", "results"])
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|post| {
            let id = js::trimmed_str(get(post, "id_hash"))?;
            let title = js::trimmed_str(get(post, "title"))?;
            let link = js::trimmed_str(get(post, "url"))
                .filter(|p| p.starts_with("/newswire/"))
                .map(|p| format!("{SITE}{p}"))
                .unwrap_or_else(|| format!("{SITE}/newswire/article/{id}"));
            let date = js::trimmed_str(get(post, "created")).and_then(created);
            let categories = tag_names(post);
            let entry = json!({
                "title": title,
                "link": link,
                "identityKey": format!("rockstar:{id}"),
                "whole": false,
                "contentSnippet": "",
                "isoDate": date,
                "enclosure": Value::Null,
                "author": categories.first().cloned().unwrap_or_else(|| "Rockstar Games".to_string()),
                "guid": link,
                "categories": categories,
            });
            Some((date.unwrap_or_default(), entry))
        })
        .collect();
    // Newest first, as feeds are: the list puts a pinned post on top.
    posts.sort_by(|a, b| b.0.cmp(&a.0));
    posts.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GTA_ONLINE: &str = "https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22en_us%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    // The answer of 18.12.2026 without a tag (shortened): the pinned launch
    // post first, then by date.
    fn newswire() -> Value {
        json!({ "data": { "posts": { "results": [
            { "id_hash": "39akk424a9oo53",
              "url": "/newswire/article/39akk424a9oo53/grand-theft-auto-vi-now-available",
              "title": "Grand Theft Auto VI Now Available", "created": "11/19/26, 3:00\u{202f}PM",
              "primary_tags": [{ "name": "Grand Theft Auto VI" }], "secondary_tags": null },
            { "id_hash": "517818k95a4k58",
              "url": "/newswire/article/517818k95a4k58/gta-members-can-claim-a-supercar-and-more-in-gta-online",
              "title": "GTA+ Members Can Claim a Supercar and More in GTA Online",
              "created": "12/10/26, 3:00\u{202f}PM",
              "primary_tags": [{ "name": "GTA Online" }], "secondary_tags": null },
            { "id_hash": "178a115o743442", "url": "",
              "title": "GTA+ Members Can Now Claim a Free Grotti Itali RSX",
              "created": "11/6/26, 8:00\u{202f}PM",
              "primary_tags": [{ "name": "GTA Online" }],
              "secondary_tags": [{ "name": "GTA+" }, { "name": "GTA Online" }] }
        ] } }, "errors": null })
    }

    #[test]
    fn reads_the_newswire_newest_first_with_utc_dates() {
        let items = parse(GTA_ONLINE, &body(newswire()));
        assert_eq!(items.len(), 3);
        assert_eq!(
            items[0]["title"],
            "GTA+ Members Can Claim a Supercar and More in GTA Online"
        );
        assert_eq!(
            items[0]["link"],
            "https://www.rockstargames.com/newswire/article/517818k95a4k58/gta-members-can-claim-a-supercar-and-more-in-gta-online"
        );
        assert_eq!(items[0]["identityKey"], "rockstar:517818k95a4k58");
        assert_eq!(items[0]["isoDate"], "2026-12-10T15:00:00.000Z");
        assert_eq!(items[0]["author"], "GTA Online");
        assert_eq!(items[1]["title"], "Grand Theft Auto VI Now Available");
        assert_eq!(items[1]["isoDate"], "2026-11-19T15:00:00.000Z");
        // No path: the article link from the id; tags once each.
        assert_eq!(
            items[2]["link"],
            "https://www.rockstargames.com/newswire/article/178a115o743442"
        );
        assert_eq!(items[2]["isoDate"], "2026-11-06T20:00:00.000Z");
        assert_eq!(items[2]["categories"], json!(["GTA Online", "GTA+"]));
    }

    #[test]
    fn dates_take_any_space_before_the_hour_mark_and_a_short_month() {
        assert_eq!(
            created("5/6/25, 10:00 AM").as_deref(),
            Some("2025-05-06T10:00:00.000Z")
        );
        assert_eq!(
            created("11/6/25, 9:05\u{202f}PM").as_deref(),
            Some("2025-11-06T21:05:00.000Z")
        );
        assert_eq!(
            created("12/5/23,\u{a0}1:00\u{202f}PM").as_deref(),
            Some("2023-12-05T13:00:00.000Z")
        );
        assert_eq!(created("yesterday"), None);
    }

    #[test]
    fn an_empty_list_is_an_answer_an_error_is_not_and_other_urls_are_not_read() {
        let empty = body(json!({ "data": { "posts": { "results": [] } }, "errors": null }));
        assert!(answered(&empty));
        assert!(parse(GTA_ONLINE, &empty).is_empty());
        let error = body(json!({ "data": null, "errors": [{ "message":
            "We were unable to process your request (FieldsOnCorrectType)." }] }));
        assert!(!answered(&error));
        assert!(parse(GTA_ONLINE, &error).is_empty());
        assert!(is_api(GTA_ONLINE));
        assert!(!is_api("https://graph.rockstargames.com/"));
        assert!(!is_api(
            "https://www.rockstargames.com/newswire?query=posts"
        ));
        assert!(parse("https://example.com/feed.json", &body(newswire())).is_empty());
    }
}
