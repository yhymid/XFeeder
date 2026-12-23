//! What changed in a Steam game, in words (`SteamPics.Details`).
//!
//! Steam's product info has names and numbers: `common/review_percentage` was
//! 86 and is 85, `common/steam_deck_compatibility/category` was 2 and is 3.
//! SteamDB's History page lists them like that. Here a changelist becomes a
//! few lines: "Reviews: 86% → 85%", "Steam Deck: Playable → Verified",
//! "Languages added: Polish, Czech".
//!
//! Builds and branches are not here: they are posts of their own kind. What
//! has no words is named by its last part ("Also: …").
//!
//! What changes most, of 296 changes that said something or nothing in 40
//! minutes of 23.12.2026: 41 times a build, 43 times pictures of the store
//! page, 16 times the share of good reviews, a few times systems, languages
//! and features. Of the rest anonymous Steam only shows that they were.

use std::collections::{BTreeMap, BTreeSet};

/// Steam's info of an app: `a/b/c` → value.
type Flat = BTreeMap<String, String>;
/// A name with its value before and after.
type Change = (String, Option<String>, Option<String>);

const MOST_LINES: usize = 10;
/// So many names in a line; the rest is a number.
const MOST_NAMES: usize = 8;

fn same(value: &str) -> String {
    value.trim().to_string()
}

fn date(value: &str) -> String {
    value
        .parse()
        .ok()
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
        .map_or_else(|| same(value), |date| date.format("%-d %b %Y").to_string())
}

fn percent(value: &str) -> String {
    format!("{value}%")
}

fn system(value: &str) -> &str {
    match value {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

fn systems(value: &str) -> String {
    let names: Vec<&str> = value.split(',').map(str::trim).map(system).collect();
    names.join(", ")
}

/// The name with this number, or the number.
fn named(names: &[(u32, &str)], value: &str) -> String {
    let number = value.parse().ok();
    names
        .iter()
        .find(|(n, _)| Some(*n) == number)
        .map_or_else(|| same(value), |(_, name)| name.to_string())
}

fn deck(value: &str) -> String {
    let names = [
        (0, "Unknown"),
        (1, "Unsupported"),
        (2, "Playable"),
        (3, "Verified"),
    ];
    named(&names, value)
}

fn steam_os(value: &str) -> String {
    let names = [(0, "Unknown"), (1, "Unsupported"), (2, "Compatible")];
    named(&names, value)
}

fn rating(value: &str) -> String {
    let names = [
        (0, "None"),
        (1, "Overwhelmingly Negative"),
        (2, "Very Negative"),
        (3, "Negative"),
        (4, "Mostly Negative"),
        (5, "Mixed"),
        (6, "Mostly Positive"),
        (7, "Positive"),
        (8, "Very Positive"),
        (9, "Overwhelmingly Positive"),
    ];
    named(&names, value)
}

type Words = fn(&str) -> String;

/// Names with one value, the most interesting first.
const VALUES: [(&str, &str, Words); 15] = [
    ("common/name", "Name", same),
    ("common/type", "Type", same),
    ("common/releasestate", "Release state", same),
    ("common/steam_release_date", "Release date", date),
    ("common/original_release_date", "First release", date),
    ("common/oslist", "Systems", systems),
    (
        "common/steam_deck_compatibility/category",
        "Steam Deck",
        deck,
    ),
    (
        "common/steam_deck_compatibility/steamos_compatibility",
        "SteamOS",
        steam_os,
    ),
    ("common/controller_support", "Controller support", same),
    ("common/review_score", "Rating", rating),
    ("common/review_percentage", "Reviews", percent),
    ("common/metacritic_score", "Metacritic", same),
    ("common/parent", "Belongs to app", same),
    ("extended/homepage", "Website", same),
    ("depots/privatebranches", "Private branches", same),
];

/// Names that say the same as others or nothing to a reader.
const SILENT: [&str; 14] = [
    "common/gameid",
    "common/osextended",
    "common/osarch",
    "common/oscpu",
    "common/primary_genre",
    "common/noeulas",
    "common/languages",
    "common/timeline_marker",
    "common/controllertagwizard",
    "common/review_percentage_bombs",
    "common/review_score_bombs",
    "extended/developer",
    "extended/publisher",
    "depots/overridescddb",
];

/// Parts of the info that change as a whole, by the start of their names.
const PARTS: [(&str, &str); 10] = [
    ("config/launch/", "Launch options"),
    ("config/", "Configuration"),
    ("ufs/", "Steam Cloud"),
    ("install/", "Installation"),
    ("common/eulas/", "License agreement"),
    ("common/content_descriptors", "Content descriptors"),
    ("common/steam_deck_compatibility/", "Steam Deck tests"),
    ("common/store_tags/", "Store tags"),
    ("common/community_", "Community hub"),
    ("common/workshop_", "Workshop"),
];

const PICTURES: [(&str, &str); 11] = [
    ("common/header_image", "header"),
    ("common/small_capsule", "capsule"),
    (
        "common/library_assets_full/library_header",
        "library header",
    ),
    (
        "common/library_assets_full/library_capsule",
        "library capsule",
    ),
    ("common/library_assets_full/library_hero", "library hero"),
    ("common/library_assets_full/library_logo", "logo"),
    ("common/library_assets/", "library"),
    ("common/logo", "logo"),
    ("common/store_screenshot", "screenshots"),
    ("common/store_asset", ""),
    // Last: `icon` is in several names.
    ("common/icon", "icon"),
];

fn picture(name: &str) -> Option<&'static str> {
    let icon = ["common/client", "common/linuxclienticon"];
    if icon.iter().any(|start| name.starts_with(start)) {
        return Some("icon");
    }
    PICTURES
        .iter()
        .find(|(start, _)| name.starts_with(start))
        .map(|(_, what)| *what)
}

/// Steam's names for features (`IStoreBrowseService/GetStoreCategories`,
/// 23.12.2026), without what is a kind of product.
const FEATURES: [(u32, &str); 60] = [
    (1, "Multi-player"),
    (2, "Single-player"),
    (8, "Valve Anti-Cheat"),
    (9, "Co-op"),
    (13, "Captions"),
    (14, "Commentary"),
    (15, "Stats"),
    (17, "Level editor"),
    (18, "Partial controller support"),
    (20, "MMO"),
    (22, "Steam Achievements"),
    (23, "Steam Cloud"),
    (24, "Shared/Split Screen"),
    (25, "Steam Leaderboards"),
    (27, "Cross-Platform Multiplayer"),
    (28, "Full controller support"),
    (29, "Steam Trading Cards"),
    (30, "Steam Workshop"),
    (31, "VR Support"),
    (32, "Steam Turn Notifications"),
    (35, "In-App Purchases"),
    (36, "Online PvP"),
    (37, "Shared/Split Screen PvP"),
    (38, "Online Co-op"),
    (39, "Shared/Split Screen Co-op"),
    (40, "SteamVR Collectibles"),
    (41, "Remote Play on Phone"),
    (42, "Remote Play on Tablet"),
    (43, "Remote Play on TV"),
    (44, "Remote Play Together"),
    (47, "LAN PvP"),
    (48, "LAN Co-op"),
    (49, "PvP"),
    (50, "Additional High-Quality Audio"),
    (51, "Steam Workshop"),
    (52, "Tracked Controller Support"),
    (53, "VR Supported"),
    (54, "VR Only"),
    (55, "DualShock"),
    (57, "DualSense"),
    (59, "Steam Input API"),
    (60, "Gamepad Recommended"),
    (61, "HDR"),
    (62, "Family Sharing"),
    (63, "Steam Timeline"),
    (64, "Adjustable Text Size"),
    (65, "Subtitle Options"),
    (66, "Color Alternatives"),
    (67, "Camera Comfort"),
    (68, "Custom Volume Controls"),
    (69, "Stereo Sound"),
    (70, "Surround Sound"),
    (71, "Narrated Game Menus"),
    (72, "Chat Speech-to-text"),
    (73, "Chat Text-to-speech"),
    (74, "Playable without Timed Input"),
    (75, "Keyboard Only Option"),
    (76, "Mouse Only Option"),
    (78, "Adjustable Difficulty"),
    (79, "Save Anytime"),
];

const GENRES: [(u32, &str); 12] = [
    (1, "Action"),
    (2, "Strategy"),
    (3, "RPG"),
    (4, "Casual"),
    (9, "Racing"),
    (18, "Sports"),
    (23, "Indie"),
    (25, "Adventure"),
    (28, "Simulation"),
    (29, "Massively Multiplayer"),
    (37, "Free To Play"),
    (70, "Early Access"),
];

/// Steam's names for languages that are not a language's own.
fn language(name: &str) -> String {
    let known = match name {
        "schinese" => "Simplified Chinese",
        "tchinese" => "Traditional Chinese",
        "koreana" => "Korean",
        "brazilian" => "Portuguese (Brazil)",
        "latam" => "Spanish (Latin America)",
        other => {
            let mut letters = other.chars();
            return letters.next().map_or(String::new(), |first| {
                first.to_uppercase().chain(letters).collect()
            });
        }
    };
    known.into()
}

/// The names below `start`, each with what follows it.
fn below<'a>(flat: &'a Flat, start: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    flat.range(start.to_string()..)
        .map_while(move |(name, value)| Some((name.strip_prefix(start)?, value.as_str())))
}

fn languages(flat: &Flat, what: &str) -> BTreeSet<String> {
    below(flat, "common/supported_languages/")
        .filter(|(name, value)| {
            name.split_once('/').is_some_and(|n| n.1 == what) && *value == "true"
        })
        .filter_map(|(name, _)| Some(language(name.split_once('/')?.0)))
        .collect()
}

fn features(flat: &Flat) -> BTreeSet<String> {
    below(flat, "common/category/category_")
        .filter_map(|(number, _)| {
            let number = number.parse::<u32>().ok()?;
            let (_, name) = FEATURES.iter().find(|(n, _)| *n == number)?;
            Some(name.to_string())
        })
        .collect()
}

fn genres(flat: &Flat) -> BTreeSet<String> {
    below(flat, "common/genres/")
        .map(|(_, number)| named(&GENRES, number))
        .collect()
}

fn add_ons(flat: &Flat) -> BTreeSet<String> {
    let list = flat.get("extended/listofdlc").map_or("", String::as_str);
    let ids = list.split(',').map(str::trim).filter(|id| !id.is_empty());
    ids.map(str::to_string).collect()
}

fn depots(flat: &Flat) -> BTreeSet<String> {
    let numbers = below(flat, "depots/").filter_map(|(name, _)| {
        let depot = name.split_once('/')?.0;
        depot.bytes().all(|b| b.is_ascii_digit()).then_some(depot)
    });
    numbers
        .map(|depot| {
            let on = flat
                .get(&format!("depots/{depot}/config/oslist"))
                .filter(|on| !on.trim().is_empty());
            on.map_or(depot.to_string(), |on| format!("{depot} ({})", systems(on)))
        })
        .collect()
}

/// Developers, publishers or franchises.
fn makers(flat: &Flat, role: &str) -> Vec<String> {
    below(flat, "common/associations/")
        .filter_map(|(name, value)| Some((name.strip_suffix("/type")?, value)))
        .filter(|(_, value)| *value == role)
        .filter_map(|(at, _)| flat.get(&format!("common/associations/{at}/name")).cloned())
        .collect()
}

fn list<'a>(names: impl IntoIterator<Item = &'a String>) -> String {
    let names: Vec<&str> = names.into_iter().map(String::as_str).collect();
    let mut out = names[..names.len().min(MOST_NAMES)].join(", ");
    if names.len() > MOST_NAMES {
        out.push_str(&format!(" +{}", names.len() - MOST_NAMES));
    }
    out
}

/// The changes as pairs: what, and its values.
pub fn lines(raw: &[Change], old: &Flat, new: &Flat) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (name, label, words) in VALUES {
        let Some((_, was, is)) = raw.iter().find(|(changed, ..)| changed == name) else {
            continue;
        };
        let was = was.as_deref().filter(|v| !v.trim().is_empty()).map(words);
        let is = is.as_deref().filter(|v| !v.trim().is_empty()).map(words);
        let text = match (was, is) {
            (None, Some(is)) => is,
            (Some(was), None) => format!("{was} → none"),
            (Some(was), Some(is)) if was != is => format!("{was} → {is}"),
            _ => continue,
        };
        out.push((label.into(), text));
    }
    for (role, label) in [
        ("developer", "Developer"),
        ("publisher", "Publisher"),
        ("franchise", "Franchise"),
    ] {
        let (was, is) = (makers(old, role), makers(new, role));
        match (was.is_empty(), is.is_empty()) {
            _ if was == is => {}
            (true, _) => out.push((label.into(), list(&is))),
            (_, true) => out.push((label.into(), format!("{} → none", list(&was)))),
            _ => out.push((label.into(), format!("{} → {}", list(&was), list(&is)))),
        }
    }
    for (label, was, is) in [
        (
            "Languages",
            languages(old, "supported"),
            languages(new, "supported"),
        ),
        (
            "Full audio",
            languages(old, "full_audio"),
            languages(new, "full_audio"),
        ),
        ("Genres", genres(old), genres(new)),
        ("Features", features(old), features(new)),
        ("DLC", add_ons(old), add_ons(new)),
        ("Depots", depots(old), depots(new)),
    ] {
        let added: Vec<&String> = is.difference(&was).collect();
        let removed: Vec<&String> = was.difference(&is).collect();
        for (names, how) in [(added, "added"), (removed, "removed")] {
            if !names.is_empty() {
                out.push((format!("{label} {how}"), list(names)));
            }
        }
    }
    // What is left, by its part or its own name.
    let mut pictures: Vec<&str> = Vec::new();
    let mut parts: Vec<&str> = Vec::new();
    let mut others: Vec<&str> = Vec::new();
    let note = |list: &mut Vec<&'static str>, what: &'static str| {
        if !list.contains(&what) {
            list.push(what);
        }
    };
    let told = [
        "common/associations/",
        "common/supported_languages/",
        "common/genres/",
        "common/category/",
        "extended/listofdlc",
        "depots/",
    ];
    for (name, ..) in raw {
        let silent = SILENT.iter().any(|start| name.starts_with(start))
            || told.iter().any(|start| name.starts_with(start));
        if silent || VALUES.iter().any(|(value, ..)| value == name) {
            continue;
        }
        if let Some(what) = picture(name) {
            note(&mut pictures, what);
        } else if let Some((_, part)) = PARTS.iter().find(|(start, _)| name.starts_with(start)) {
            note(&mut parts, part);
        } else {
            // `extended/a/b`: "a".
            let name = name.split('/').nth(1).unwrap_or(name);
            if !others.contains(&name) {
                others.push(name);
            }
        }
    }
    if !pictures.is_empty() {
        pictures.retain(|what| !what.is_empty());
        let which = if pictures.is_empty() {
            "store page".into()
        } else {
            pictures.join(", ")
        };
        out.push(("Pictures".into(), which));
    }
    if !parts.is_empty() || !others.is_empty() {
        let all: Vec<String> = parts.iter().chain(&others).map(|s| s.to_string()).collect();
        out.push(("Also".into(), list(&all)));
    }
    out.truncate(MOST_LINES);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(pairs: &[(&str, &str)]) -> Flat {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    /// What `lines` says about two states, one line each.
    fn told(old: &[(&str, &str)], new: &[(&str, &str)]) -> Vec<String> {
        let (old, new) = (flat(old), flat(new));
        let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        let raw: Vec<Change> = names
            .into_iter()
            .map(|k| (k.clone(), old.get(k).cloned(), new.get(k).cloned()))
            .filter(|(_, was, is)| was != is)
            .collect();
        lines(&raw, &old, &new)
            .into_iter()
            .map(|(what, values)| format!("{what}: {values}"))
            .collect()
    }

    /// Changes of 23.12.2026.
    #[test]
    fn real_changes() {
        assert_eq!(
            told(
                &[
                    ("common/review_percentage", "80"),
                    ("common/review_score", "8")
                ],
                &[
                    ("common/review_percentage", "79"),
                    ("common/review_score", "6")
                ],
            ),
            [
                "Rating: Very Positive → Mostly Positive",
                "Reviews: 80% → 79%"
            ]
        );
        // "Air Defender" comes to the Mac.
        assert_eq!(
            told(
                &[
                    ("common/oslist", "windows"),
                    ("common/osextended", ""),
                    ("depots/3985031/config/oslist", "windows"),
                    ("depots/3985031/manifests/public/gid", "1"),
                ],
                &[
                    ("common/oslist", "windows,macos"),
                    ("common/osextended", "macos64,macosapplesilicon"),
                    ("depots/3985031/config/oslist", "windows"),
                    ("depots/3985031/manifests/public/gid", "2"),
                    ("depots/3985032/config/oslist", "macos"),
                    ("depots/3985032/manifests/public/gid", "3"),
                ],
            ),
            [
                "Systems: Windows → Windows, macOS",
                "Depots added: 3985032 (macOS)"
            ]
        );
        assert_eq!(
            told(
                &[
                    ("common/supported_languages/english/supported", "true"),
                    ("common/category/category_2", "1"),
                    ("common/genres/0", "25"),
                    ("common/genres/1", "4"),
                ],
                &[
                    ("common/supported_languages/english/supported", "true"),
                    ("common/supported_languages/koreana/supported", "true"),
                    ("common/supported_languages/schinese/supported", "true"),
                    ("common/supported_languages/schinese/full_audio", "true"),
                    ("common/category/category_2", "1"),
                    ("common/category/category_22", "1"),
                    ("common/category/category_9999", "1"),
                    ("common/genres/0", "4"),
                    ("common/languages/koreana", "1"),
                ],
            ),
            [
                "Languages added: Korean, Simplified Chinese",
                "Full audio added: Simplified Chinese",
                "Genres removed: Adventure",
                "Features added: Steam Achievements",
            ]
        );
        // Pictures of the store page and the library, 43 of 296 changes.
        assert_eq!(
            told(
                &[("common/store_asset_mtime", "1")],
                &[("common/store_asset_mtime", "2")]
            ),
            ["Pictures: store page"]
        );
        assert_eq!(
            told(
                &[
                    ("common/clienticon", "a"),
                    ("common/icon", "a"),
                    ("common/store_asset_mtime", "1"),
                    ("common/library_assets_full/library_hero/image/english", "a"),
                    (
                        "common/library_assets_full/library_hero_blur/image/english",
                        "a"
                    ),
                ],
                &[],
            ),
            ["Pictures: icon, library hero"]
        );
        assert_eq!(
            told(
                &[],
                &[
                    ("common/name", "Surgecore"),
                    ("common/releasestate", "released"),
                    ("common/steam_release_date", "1798062627"),
                    ("common/steam_deck_compatibility/category", "3"),
                    ("common/associations/0/type", "developer"),
                    ("common/associations/0/name", "sixfeet"),
                    ("common/associations/1/type", "publisher"),
                    ("common/associations/1/name", "sixfeet"),
                    ("extended/listofdlc", "12,13"),
                    ("config/launch/0/executable", "a.exe"),
                    ("config/installdir", "x"),
                    ("extended/aliases", "sc"),
                ],
            ),
            [
                "Name: Surgecore",
                "Release state: released",
                "Release date: 23 Dec 2026",
                "Steam Deck: Verified",
                "Developer: sixfeet",
                "Publisher: sixfeet",
                "DLC added: 12, 13",
                "Also: Configuration, Launch options, aliases",
            ]
        );
    }

    #[test]
    fn a_new_build_alone_says_nothing_more() {
        assert!(
            told(
                &[
                    ("depots/branches/public/buildid", "1"),
                    ("depots/1/manifests/public/gid", "1")
                ],
                &[
                    ("depots/branches/public/buildid", "2"),
                    ("depots/1/manifests/public/gid", "2")
                ],
            )
            .is_empty()
        );
        // A value that is gone, one that is not a number, a long list.
        assert_eq!(
            told(
                &[
                    ("common/controller_support", "full"),
                    ("common/steam_release_date", "soon"),
                    ("extended/listofdlc", "1,2,3,4,5,6,7,8,9,10"),
                ],
                &[("common/steam_release_date", "later")],
            ),
            [
                "Release date: soon → later",
                "Controller support: full → none",
                "DLC removed: 1, 10, 2, 3, 4, 5, 6, 7 +2",
            ]
        );
    }
}
