//! NVIDIA drivers (GeForce Game Ready, Studio, Linux x64).
//!
//! NVIDIA has no driver feed: the GeForce news RSS answers 504 and
//! `XFree86/Linux-x86_64/latest.txt` lags weeks behind. Its driver pages
//! read one JSON service, chosen by product series, GPU and system:
//!
//! ```text
//! https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid=120&pfid=929&osID=57&languageCode=1033&isWHQL=1&dch=1&sort1=0&numberOfResults=3
//! ```
//!
//! Drivers are `IDS[].downloadInfo`, newest first. Every text field is
//! percent-encoded (`GeForce%20Game%20Ready%20Driver`), and `ReleaseNotes`
//! is HTML once decoded. `ID` identifies a driver. `ReleaseDateTime` is a
//! day without a time ("Tue Dec 01, 2026"). Linux drivers carry their real
//! version in `DisplayVersion` (`Version` reads "595.1120" for
//! 595.112.13). With nothing found the service still answers 200, with
//! `"Success" : "0"`: an empty feed, not an unknown format.
use chrono::{NaiveDate, TimeZone, Utc};
use serde_json::{Value, json};

use crate::js::{self, get};
use crate::parsers::Body;

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.host_str() == Some("gfwsl.geforce.com")
            && u.path().ends_with("/AjaxDriverService.php")
            && u.query_pairs()
                .any(|(k, v)| k == "func" && v == "DriverManualLookup")
    })
}

/// The service answered and found nothing (`"Success" : "0"`, no `IDS`).
pub fn found_nothing(body: &Body) -> bool {
    body.json.as_ref().is_some_and(|json| {
        js::to_string_or_empty(get(json, "Success")).trim() == "0"
            || get(json, "IDS").as_array().is_some_and(Vec::is_empty)
    })
}

/// Percent-decoding as the service encodes (`%20`, `%3C`; `+` stays a
/// plus). A broken escape is kept as written.
fn decode(text: &str) -> String {
    let raw = text.as_bytes();
    if !raw.contains(&b'%') {
        return text.to_string();
    }
    let hex = |b: u8| (b as char).to_digit(16);
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%'
            && let (Some(hi), Some(lo)) = (
                raw.get(i + 1).copied().and_then(hex),
                raw.get(i + 2).copied().and_then(hex),
            )
        {
            bytes.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn field(info: &Value, key: &str) -> String {
    decode(js::to_string_or_empty(get(info, key)).trim())
}

fn flag(info: &Value, key: &str) -> bool {
    js::to_string_or_empty(get(info, key)).trim() == "1"
}

/// "Tue Dec 01, 2026" → that day, 00:00 UTC (the service gives no time).
fn release_day(text: &str) -> Option<String> {
    let day = text.trim();
    let day = day.split_once(' ').map_or(day, |(_, rest)| rest.trim());
    let date = NaiveDate::parse_from_str(day, "%b %d, %Y").ok()?;
    Some(crate::text::iso(
        Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0)?),
    ))
}

/// The first `<img src>` of the release notes (the driver's banner).
fn banner(html: &str) -> Option<String> {
    let start = html.find("<img")?;
    let tag = &html[start..start + html[start..].find('>')?];
    let src = &tag[tag.find("src=\"")? + 5..];
    let src = &src[..src.find('"')?];
    src.starts_with("https://").then(|| src.to_string())
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(json) = &body.json else {
        return Vec::new();
    };
    get(json, "IDS")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let info = get(item, "downloadInfo");
            let id = field(info, "ID");
            let name = field(info, "Name");
            let link = field(info, "DetailsURL");
            if id.is_empty() || name.is_empty() || !link.starts_with("https://") {
                return None;
            }
            // Linux: `Version` is mangled ("595.1120"), `DisplayVersion` is
            // the real one; Windows leaves `DisplayVersion` empty.
            let version = Some(field(info, "DisplayVersion"))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| field(info, "Version"));
            let title = if version.is_empty() {
                name.clone()
            } else {
                format!("{name} {version}")
            };
            let mut notes = field(info, "ReleaseNotes");
            let image = banner(&notes);
            let download = field(info, "DownloadURL");
            if download.starts_with("https://") {
                let size = field(info, "DownloadURLFileSize");
                notes.push_str(&format!("<p><a href=\"{download}\">Download</a>"));
                if !size.is_empty() {
                    notes.push_str(&format!(" ({size})"));
                }
                notes.push_str("</p>");
            }
            let kind = if flag(info, "IsCRD") || name.contains("Studio") {
                "Studio"
            } else if name.contains("Game Ready") {
                "Game Ready"
            } else if name.starts_with("Linux") {
                "Linux"
            } else {
                "Driver"
            };
            let release = field(info, "Release");
            let mut categories = vec![kind.to_string()];
            if !release.is_empty() {
                categories.push(format!("R{release}"));
            }
            for (key, label) in [
                ("IsBeta", "Beta"),
                ("IsFeaturePreview", "New Feature Branch"),
                ("IsRecommended", "Recommended"),
                ("IsWHQL", "WHQL"),
            ] {
                if flag(info, key) {
                    categories.push(label.to_string());
                }
            }
            Some(json!({
                "title": title,
                "link": link,
                "identityKey": format!("nvidia:{id}"),
                "contentSnippet": crate::parsers::snippet(&notes, 500),
                "contentText": crate::parsers::rich(&notes),
                "isoDate": release_day(&field(info, "ReleaseDateTime")),
                "enclosure": image,
                "author": "NVIDIA",
                "guid": link,
                "categories": categories,
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRD: &str = "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid=120&pfid=929&osID=57&languageCode=1033&isWHQL=1&dch=1&sort1=0&numberOfResults=3";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    // Shapes as the service answered on 17.12.2026 (trimmed).
    fn grd() -> Value {
        json!({ "Success": "1", "IDS": [{ "downloadInfo": {
            "Success": "1", "ID": "288950",
            "Name": "GeForce%20Game%20Ready%20Driver", "Release": "620",
            "Version": "621.47", "DisplayVersion": "",
            "IsBeta": "0", "IsWHQL": "1", "IsRecommended": "0", "IsFeaturePreview": "0", "IsCRD": "0",
            "ReleaseDateTime": "Tue Dec 01, 2026",
            "DetailsURL": "https://www.nvidia.com/en-us/drivers/details/288950/",
            "DownloadURL": "https://us.download.nvidia.com/Windows/621.47/621.47-desktop-win10-win11-64bit-international-dch-whql.exe",
            "DownloadURLFileSize": "1.04 GB",
            "ReleaseNotes": "%3Cb%3EGame%20Ready%20for%20Path%20of%20Exile%202%3C/b%3E%3Cbr%20/%3EThis%20new%20Game%20Ready%20Driver%20provides%20the%20best%20gaming%20experience.%3Cbr%20/%3E%20%20%3Cbr%20/%3E%20%20%3Cb%3EFixed%20Gaming%20Bugs%3C/b%3E%3Cbr%20/%3E%20%20%3Cul%3E%3Cli%3ENioh%203%3A%20Colors%20may%20appear%20incorrect%20%5B7100570%5D%3C/li%3E%3C/ul%3E%3Cp%20align%3D%22justify%22%3E%3Cimg%20title%3D%22Game%20Ready%20Driver%22%20src%3D%22https%3A//images.nvidia.com/content/GRD/R615GA1/banner.jpg%22%20/%3E%3C/p%3E",
            "OSName": "Windows%2011" } }] })
    }

    #[test]
    fn reads_a_game_ready_driver() {
        let items = parse(GRD, &body(grd()));
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item["title"], "GeForce Game Ready Driver 621.47");
        assert_eq!(
            item["link"],
            "https://www.nvidia.com/en-us/drivers/details/288950/"
        );
        assert_eq!(item["identityKey"], "nvidia:288950");
        assert_eq!(item["isoDate"], "2026-12-01T00:00:00.000Z");
        assert_eq!(
            item["enclosure"],
            "https://images.nvidia.com/content/GRD/R615GA1/banner.jpg"
        );
        assert_eq!(item["categories"], json!(["Game Ready", "R620", "WHQL"]));
        let text = item["contentText"].as_str().unwrap();
        assert!(text.contains("Path of Exile 2"), "{text}");
        assert!(text.contains("**Fixed Gaming Bugs**"), "{text}");
        assert!(
            text.contains("Nioh 3: Colors may appear incorrect"),
            "{text}"
        );
        assert!(text.contains("Download"), "{text}");
        assert!(!text.contains('%'), "{text}");
    }

    #[test]
    fn linux_uses_the_display_version() {
        let url = GRD.replace("osID=57", "osID=12");
        let json = json!({ "Success": "3", "IDS": [{ "downloadInfo": {
            "ID": "287564", "Name": "Linux%20x64%20(AMD64/EM64T)%20Display%20Driver",
            "Release": "595", "Version": "595.1120", "DisplayVersion": "595.112.13",
            "IsBeta": "0", "IsWHQL": "0", "IsRecommended": "1", "IsFeaturePreview": "0", "IsCRD": "0",
            "ReleaseDateTime": "Mon Nov 23, 2026",
            "DetailsURL": "https://www.nvidia.com/en-us/drivers/details/287564/",
            "ReleaseNotes": "%3Cul%3E%0D%0A%20%20%3Cli%3EMinor%20bug%20fixes%20and%20improvements%3C/li%3E%0D%0A%3C/ul%3E%0D%0A" } }] });
        let items = parse(&url, &body(json));
        assert_eq!(
            items[0]["title"],
            "Linux x64 (AMD64/EM64T) Display Driver 595.112.13"
        );
        assert_eq!(
            items[0]["categories"],
            json!(["Linux", "R595", "Recommended"])
        );
        assert_eq!(items[0]["isoDate"], "2026-11-23T00:00:00.000Z");
        assert_eq!(items[0]["enclosure"], Value::Null);
    }

    #[test]
    fn nothing_found_is_an_empty_feed() {
        let none = body(json!({ "Success": "0" }));
        assert!(found_nothing(&none));
        assert!(parse(GRD, &none).is_empty());
        assert!(!found_nothing(&body(grd())));
    }

    #[test]
    fn only_its_own_service() {
        assert!(is_api(GRD));
        assert!(!is_api(
            "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=Other"
        ));
        assert!(!is_api(
            "https://example.com/AjaxDriverService.php?func=DriverManualLookup"
        ));
        assert!(parse("https://example.com/feed.json", &body(grd())).is_empty());
    }

    #[test]
    fn decodes_percent_escapes_and_keeps_broken_ones() {
        assert_eq!(decode("a%20b%3Cc%3E"), "a b<c>");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz%2"), "%zz%2");
        assert_eq!(decode("caf%C3%A9"), "café");
        assert_eq!(decode("a+b"), "a+b");
    }
}
