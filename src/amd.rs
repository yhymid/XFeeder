//! AMD drivers (Radeon "AMD Software: Adrenalin Edition", Radeon Software
//! for Linux, chipset drivers) from AMD's driver pages.
//!
//! AMD has no driver API or RSS, and its release-notes index needs
//! JavaScript. The page of a product lists the current packages per system,
//! and it is served with every package already in the HTML:
//!
//! ```text
//! https://www.amd.com/en/support/downloads/drivers.html/graphics/radeon-rx/radeon-rx-9000-series/amd-radeon-rx-9070-xt.html
//! https://www.amd.com/en/support/downloads/drivers.html/chipsets/am5/x870e.html
//! ```
//!
//! Per system (`<h2>` "Windows 11 - 64-Bit Edition", "Ubuntu x86 64-Bit")
//! every package is an `<article>`: the name (`<h4>`), then the labels
//! "Revision Number", "File Size" and "Release Date" each followed by its
//! value, a download button without an address, and hidden details with a
//! "Release Notes" link. The page is read as a sequence of text blocks and
//! links, so a change of classes or nesting does not break it; a package is
//! found by its "Revision Number" label (the only label AMD does not
//! translate), and its size and date by their shape.
//!
//! One package is listed under several systems (Windows 10 and 11), and a
//! Linux release once per distribution ("… version 26.17 for Ubuntu
//! 24.04.5 HWE"): each becomes one entry, with the systems as categories.
//! Packages without a revision (the "Auto-Detect and Install" tool, which
//! comes back with every driver) are not entries. The date is the release
//! day without a time. AMD sometimes serves the page without the driver
//! block; that is "no data", never "the driver was removed".
use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Node};
use serde_json::{Value, json};

use crate::parsers::Body;

/// Entries kept from one page (a "Previous Versions" page lists years).
const MAX_ENTRIES: usize = 30;
const REVISION: &str = "Revision Number";
const SIZE: &str = "File Size";
const DATE: &str = "Release Date";

pub fn is_page(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some("www.amd.com")
            && (u.path().contains("/support/downloads/drivers.html/")
                || u.path()
                    .contains("/support/downloads/previous-drivers.html/"))
    })
}

#[derive(Debug, PartialEq)]
enum Token {
    Text { text: String, heading: bool },
    Link { href: String, text: String },
}

/// Elements whose text runs on with what is around it.
fn inline(name: &str) -> bool {
    matches!(
        name,
        "abbr"
            | "b"
            | "bdi"
            | "bdo"
            | "cite"
            | "code"
            | "data"
            | "dfn"
            | "em"
            | "font"
            | "i"
            | "kbd"
            | "mark"
            | "q"
            | "s"
            | "samp"
            | "small"
            | "span"
            | "strong"
            | "sub"
            | "sup"
            | "time"
            | "u"
            | "var"
    )
}

struct Tokens {
    out: Vec<Token>,
    text: String,
    heading: bool,
}

impl Tokens {
    fn flush(&mut self) {
        let text = self.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            self.out.push(Token::Text {
                text,
                heading: self.heading,
            });
        }
        self.text.clear();
        self.heading = false;
    }

    fn walk(&mut self, element: ElementRef<'_>, heading: bool) {
        let name = element.value().name();
        if matches!(
            name,
            "script" | "style" | "noscript" | "template" | "svg" | "head" | "iframe"
        ) {
            return;
        }
        if name == "br" {
            self.flush();
            return;
        }
        if name == "a"
            && let Some(href) = element.value().attr("href")
        {
            self.flush();
            let text = element.text().collect::<String>();
            self.out.push(Token::Link {
                href: href.trim().to_string(),
                text: text.split_whitespace().collect::<Vec<_>>().join(" "),
            });
            return;
        }
        let heading = heading || matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
        let block = !inline(name);
        if block {
            self.flush();
        }
        for child in element.children() {
            match child.value() {
                Node::Text(text) => {
                    if !text.trim().is_empty() {
                        self.heading |= heading;
                    }
                    self.text.push(' ');
                    self.text.push_str(text);
                }
                Node::Element(_) => {
                    if let Some(child) = ElementRef::wrap(child) {
                        self.walk(child, heading);
                    }
                }
                _ => {}
            }
        }
        if block {
            self.flush();
        }
    }
}

fn tokens(html: &str) -> Vec<Token> {
    // `walk` goes into the tree by recursion: a page nested without end
    // would take the parser minutes, and the stack after it.
    if crate::parsers::html_too_deep(html) {
        return Vec::new();
    }
    let doc = Html::parse_document(html);
    let mut tokens = Tokens {
        out: Vec::new(),
        text: String::new(),
        heading: false,
    };
    tokens.walk(doc.root_element(), false);
    tokens.flush();
    tokens.out
}

static DAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$").unwrap());
static BYTES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[0-9]+(?:[.,][0-9]+)?\s?[KMGT]i?B$").unwrap());
static VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9]+(?:\.[0-9]+)+(?:[a-z](?-u:\b))?").unwrap());
static OS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?-u:\b)(windows|linux|rhel|ubuntu|sles|suse|debian|fedora|centos)(?-u:\b)")
        .unwrap()
});
/// "Radeon™ Software for Linux® version 26.17 for Ubuntu 24.04.5 HWE".
static PER_SYSTEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(.*?\bversion)\s+([0-9][\w.]*)\s+for\s+(.+)$").unwrap());

/// A text that is a value after `label`: either the rest of the block
/// ("Revision Number 26.17") or nothing (the value is the next block).
fn after_label<'a>(text: &'a str, label: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(label)?;
    (rest.is_empty() || rest.starts_with([' ', ':'])).then(|| rest.trim_start_matches(':').trim())
}

fn is_label(text: &str) -> bool {
    [REVISION, SIZE, DATE]
        .iter()
        .any(|label| after_label(text, label).is_some())
}

#[derive(Debug, Default)]
struct Package {
    system: Option<String>,
    name: String,
    revision: String,
    size: String,
    day: String,
    notes: Option<String>,
    about: Vec<String>,
}

fn text_at(tokens: &[Token], i: usize) -> Option<(&str, bool)> {
    match tokens.get(i)? {
        Token::Text { text, heading } => Some((text.as_str(), *heading)),
        Token::Link { .. } => None,
    }
}

fn packages(tokens: &[Token]) -> Vec<Package> {
    let labels: Vec<usize> = (0..tokens.len())
        .filter(|&i| text_at(tokens, i).is_some_and(|(t, _)| after_label(t, REVISION).is_some()))
        .collect();
    let mut found = Vec::new();
    for &at in &labels {
        let Some(name_at) = (0..at).rev().find(|&i| text_at(tokens, i).is_some()) else {
            continue;
        };
        let name = text_at(tokens, name_at).map(|(t, _)| t).unwrap_or_default();
        if is_label(name) {
            continue;
        }
        let system = (0..name_at).rev().find_map(|i| {
            text_at(tokens, i)
                .filter(|(t, heading)| *heading && OS.is_match(t) && !t.contains("Software"))
                .map(|(t, _)| t.to_string())
        });
        let mut package = Package {
            system,
            name: name.to_string(),
            ..Package::default()
        };
        let label_text = text_at(tokens, at).map(|(t, _)| t).unwrap_or_default();
        package.revision = after_label(label_text, REVISION)
            .unwrap_or_default()
            .to_string();
        let mut last_label = Some(REVISION);
        for token in &tokens[at + 1..] {
            match token {
                Token::Link { href, text } => {
                    let lower = href.to_ascii_lowercase();
                    if package.notes.is_none()
                        && (lower.contains("release-notes")
                            || lower.contains("/rn-")
                            || text.eq_ignore_ascii_case("release notes"))
                    {
                        package.notes = Some(href.clone());
                    }
                }
                Token::Text { text, heading } => {
                    if let Some(label) = [REVISION, SIZE, DATE]
                        .into_iter()
                        .find(|label| after_label(text, label).is_some())
                    {
                        if label == REVISION {
                            break;
                        }
                        let value = after_label(text, label).unwrap_or_default();
                        if !value.is_empty() {
                            match label {
                                SIZE => package.size = value.to_string(),
                                _ => package.day = value.to_string(),
                            }
                            last_label = None;
                        } else {
                            last_label = Some(label);
                        }
                        continue;
                    }
                    // The next system, category ("Driver") or package.
                    if *heading {
                        break;
                    }
                    let label = last_label.take();
                    if DAY.is_match(text) && package.day.is_empty() {
                        package.day = text.clone();
                    } else if BYTES.is_match(text) && package.size.is_empty() {
                        package.size = text.clone();
                    } else if label == Some(REVISION) && package.revision.is_empty() {
                        package.revision = text.clone();
                    } else if !package.day.is_empty()
                        && text.len() >= 20
                        && !text.starts_with("Download")
                        && package.about.len() < 3
                    {
                        package.about.push(text.clone());
                    }
                }
            }
        }
        found.push(package);
    }
    found
}

/// "Windows 11 - 64-Bit Edition" → "Windows 11"; "RHEL x86 64-Bit" → "RHEL".
fn short_system(system: &str) -> String {
    let system = system.split(" - ").next().unwrap_or(system);
    let cut = [" x86", " x64", " 64-Bit", " 32-Bit"]
        .iter()
        .filter_map(|tail| system.find(tail))
        .min()
        .unwrap_or(system.len());
    system[..cut].trim().to_string()
}

fn slug(text: &str) -> String {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

fn absolute(href: &str) -> Option<String> {
    let base = url::Url::parse("https://www.amd.com/").ok()?;
    let url = base.join(href).ok()?;
    matches!(url.scheme(), "https" | "http").then(|| url.to_string())
}

/// Text put into the HTML that is turned into the post.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

struct Entry {
    key: String,
    title: String,
    day: String,
    revision: String,
    size: String,
    notes: Option<String>,
    about: Vec<String>,
    systems: Vec<String>,
    flags: Vec<&'static str>,
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_page(url) || !body.text.contains(REVISION) {
        return Vec::new();
    }
    let mut entries: Vec<Entry> = Vec::new();
    for package in packages(&tokens(&body.text)) {
        if package.revision.is_empty() || !DAY.is_match(&package.day) {
            continue;
        }
        let version = VERSION
            .find(&package.revision)
            .map_or(package.revision.as_str(), |m| m.as_str());
        let (family, title, distro) = match PER_SYSTEM.captures(&package.name) {
            Some(c) => (
                c[1].to_string(),
                format!("{} {}", &c[1], &c[2]),
                Some(c[3].to_string()),
            ),
            None => {
                let title = if package.name.contains(version) {
                    package.name.clone()
                } else {
                    // "Adrenalin 26.12.1 WHQL (Recommended)": the name
                    // already says "Adrenalin".
                    let revision = match package.revision.split_once(' ') {
                        Some((word, rest))
                            if !word.contains(version) && package.name.contains(word) =>
                        {
                            rest
                        }
                        _ => &package.revision,
                    };
                    format!("{} {}", package.name, revision)
                };
                (package.name.clone(), title, None)
            }
        };
        let key = format!("amd:{}:{}", slug(&family), version);
        let mut systems: Vec<String> = package.system.iter().map(|s| short_system(s)).collect();
        systems.extend(distro);
        let entry = match entries.iter_mut().find(|e| e.key == key) {
            Some(entry) => entry,
            None => {
                if entries.len() == MAX_ENTRIES {
                    continue;
                }
                let flags = [
                    ("WHQL", "WHQL"),
                    ("Recommended", "Recommended"),
                    ("Optional", "Optional"),
                    ("Beta", "Beta"),
                    ("Preview", "Preview"),
                ]
                .into_iter()
                .filter(|(word, _)| package.revision.contains(word))
                .map(|(_, flag)| flag)
                .collect();
                entries.push(Entry {
                    key,
                    title,
                    day: package.day.clone(),
                    revision: package.revision.clone(),
                    size: package.size.clone(),
                    notes: package.notes.as_deref().and_then(absolute),
                    about: package.about.clone(),
                    systems: Vec::new(),
                    flags,
                });
                entries.last_mut().expect("just pushed")
            }
        };
        if entry.notes.is_none() {
            entry.notes = package.notes.as_deref().and_then(absolute);
        }
        for system in systems {
            if !entry.systems.contains(&system) {
                entry.systems.push(system);
            }
        }
    }
    entries
        .into_iter()
        .map(|e| {
            let mut html = format!("<p>Revision: {}", escape(&e.revision));
            if !e.size.is_empty() {
                html.push_str(&format!("<br>File size: {}", escape(&e.size)));
            }
            if !e.systems.is_empty() {
                html.push_str(&format!("<br>For: {}", escape(&e.systems.join(", "))));
            }
            html.push_str("</p>");
            for line in &e.about {
                html.push_str(&format!("<p>{}</p>", escape(line)));
            }
            if let Some(notes) = &e.notes {
                html.push_str(&format!(
                    "<p><a href=\"{}\">Release notes</a></p>",
                    escape(notes)
                ));
            }
            let link = e.notes.clone().unwrap_or_else(|| url.to_string());
            let mut categories = e.systems.clone();
            categories.extend(e.flags.iter().map(|f| f.to_string()));
            json!({
                "title": e.title,
                "link": link,
                "identityKey": e.key,
                "whole": e.notes.is_none(),
                "contentSnippet": crate::parsers::snippet(&html, 500),
                "contentText": crate::parsers::rich(&html),
                "isoDate": format!("{}T00:00:00.000Z", e.day),
                "author": "AMD",
                "guid": link,
                "categories": categories,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://www.amd.com/en/support/downloads/drivers.html/graphics/radeon-rx/radeon-rx-9000-series/amd-radeon-rx-9070-xt.html";

    fn body(html: &str) -> Body {
        Body {
            text: html.to_string(),
            json: None,
            xml: Default::default(),
        }
    }

    fn article(name: &str, revision: Option<&str>, size: &str, day: &str, details: &str) -> String {
        let revision = match revision {
            Some(r) => format!("<div class=\"c\"><strong>Revision Number</strong><p>{r}</p></div>"),
            None => "<strong>Revision Number</strong>".to_string(),
        };
        format!(
            r#"<article class="driver"><div><h4 class="t">{name}</h4>{revision}
            <div><strong>File Size</strong><p>{size}</p></div>
            <div><strong>Release Date</strong><p>{day}</p></div>
            <button data-x="y">Download<sup>*</sup><span class="sr-only">{name}</span><span class="i"></span></button>
            <div class="details"><button>Driver Details<span></span></button><div hidden>{details}</div></div></div></article>"#
        )
    }

    fn system(name: &str, articles: &[String]) -> String {
        format!(
            r#"<div class="cmp-accordion__item"><h2><button>{name}</button></h2>
            <div class="panel"><div><h3>Driver</h3>{}</div></div></div>"#,
            articles.concat()
        )
    }

    // The layout of the RX 9070 XT page, as rendered on 17.12.2026.
    fn page() -> String {
        let auto = article(
            "Auto-Detect and Install",
            None,
            "46 MB",
            "2026-12-16",
            "<p>This tool is designed to detect the model of AMD graphics card.</p>",
        );
        let adrenalin = article(
            "AMD Software: Adrenalin Edition",
            Some("Adrenalin 26.12.1 WHQL (Recommended)"),
            "983 MB",
            "2026-12-16",
            r#"<p>For users with paired RDNA series graphics products, access the combined build linked in the release notes below.</p>
            <p><a href="/en/resources/support-articles/release-notes/RN-RAD-WIN-26-12-1.html" title="wrong">Release Notes</a></p>"#,
        );
        let ubuntu = |distro: &str| {
            article(
                &format!("Radeon™ Software for Linux® version 26.17 for {distro}"),
                Some("26.17"),
                "14 KB",
                "2026-11-18",
                "<p>Installation Instructions*</p><p>sudo apt update</p>",
            )
        };
        format!(
            r#"<html><head><title>x</title><script>var a = "Revision Number";</script></head><body>
            <header><a href="/en.html">AMD</a></header><main><h1>AMD Radeon™ RX 9070 XT Drivers and Downloads - Latest Version</h1>
            <section><h2>Drivers and Software</h2><p>AMD software and drivers are designed to work best for up-to-date operating systems.</p>
            <div class="cmp-accordion">{}{}{}</div>
            <p>*By clicking the "Download" button, you are confirming <a href="/en/legal/eula.html">End User License Agreement</a>.</p>
            <a href="https://www.amd.com/en/support/downloads/previous-drivers.html/x.html">Previous Versions</a></section>
            <section><h2>Specifications</h2><ul><li><h2><button>General</button></h2></li></ul></section></main>
            <footer><h6>Company</h6><a href="/en/corporate.html">About AMD</a></footer></body></html>"#,
            system(
                "Windows 11 - 64-Bit Edition",
                &[auto.clone(), adrenalin.clone()]
            ),
            system("Windows 10 - 64-Bit Edition", &[auto, adrenalin]),
            system(
                "Ubuntu x86 64-Bit",
                &[ubuntu("Ubuntu 24.04.5 HWE"), ubuntu("Ubuntu 26.04.1")]
            ),
        )
    }

    #[test]
    fn reads_the_packages_of_a_driver_page() {
        let items = parse(PAGE, &body(&page()));
        assert_eq!(items.len(), 2, "{items:#?}");
        let adrenalin = &items[0];
        assert_eq!(
            adrenalin["title"],
            "AMD Software: Adrenalin Edition 26.12.1 WHQL (Recommended)"
        );
        assert_eq!(
            adrenalin["link"],
            "https://www.amd.com/en/resources/support-articles/release-notes/RN-RAD-WIN-26-12-1.html"
        );
        assert_eq!(
            adrenalin["identityKey"],
            "amd:amd-software-adrenalin-edition:26.12.1"
        );
        assert_eq!(adrenalin["isoDate"], "2026-12-16T00:00:00.000Z");
        assert_eq!(
            adrenalin["categories"],
            json!(["Windows 11", "Windows 10", "WHQL", "Recommended"])
        );
        let text = adrenalin["contentText"].as_str().unwrap();
        assert!(
            text.contains("Revision: Adrenalin 26.12.1 WHQL (Recommended)"),
            "{text}"
        );
        assert!(text.contains("File size: 983 MB"), "{text}");
        assert!(text.contains("paired RDNA series"), "{text}");
        assert!(text.contains("[Release notes](https://www.amd.com/en/resources/support-articles/release-notes/RN-RAD-WIN-26-12-1.html)"), "{text}");

        let linux = &items[1];
        assert_eq!(linux["title"], "Radeon™ Software for Linux® version 26.17");
        assert_eq!(
            linux["identityKey"],
            "amd:radeon-software-for-linux-version:26.17"
        );
        assert_eq!(linux["link"], PAGE);
        assert_eq!(
            linux["categories"],
            json!(["Ubuntu", "Ubuntu 24.04.5 HWE", "Ubuntu 26.04.1"])
        );
        assert_eq!(linux["isoDate"], "2026-11-18T00:00:00.000Z");
    }

    #[test]
    fn a_page_without_the_driver_block_is_no_data() {
        let html = page();
        let cut = html.find("<div class=\"cmp-accordion\">").unwrap();
        let end = html.find("<p>*By clicking").unwrap();
        let empty = format!("{}{}", &html[..cut], &html[end..]);
        assert!(parse(PAGE, &body(&empty)).is_empty());
    }

    #[test]
    fn values_in_the_label_block_and_other_layouts() {
        // Label and value in one block, other tags, a chipset package.
        let html = r#"<h2>Windows 11 - 64-Bit Edition</h2><div><h5>AMD Chipset Drivers</h5>
            <dl><dt>Revision Number <span>8.09.28.1124</span></dt><dt>File Size</dt><dd>58 MB</dd>
            <dt>Release Date: 2026-11-24</dt></dl><a href="/en/resources/support-articles/release-notes/RN-RYZEN-CHIPSET-8-09-28-1124.html">Release Notes</a></div>"#;
        let url = "https://www.amd.com/en/support/downloads/drivers.html/chipsets/am5/x870e.html";
        let items = parse(url, &body(html));
        assert_eq!(items.len(), 1, "{items:#?}");
        assert_eq!(items[0]["title"], "AMD Chipset Drivers 8.09.28.1124");
        assert_eq!(
            items[0]["identityKey"],
            "amd:amd-chipset-drivers:8.09.28.1124"
        );
        assert_eq!(items[0]["isoDate"], "2026-11-24T00:00:00.000Z");
        assert_eq!(items[0]["categories"], json!(["Windows 11"]));
        assert!(
            items[0]["contentText"]
                .as_str()
                .unwrap()
                .contains("File size: 58 MB")
        );
    }

    #[test]
    fn only_amd_driver_pages() {
        assert!(is_page(PAGE));
        assert!(is_page(
            "https://www.amd.com/en/support/downloads/previous-drivers.html/graphics/radeon-rx/radeon-rx-9000-series/amd-radeon-rx-9070-xt.html"
        ));
        assert!(!is_page(
            "https://www.amd.com/en/products/graphics/desktops/radeon.html"
        ));
        assert!(!is_page(
            "https://example.com/support/downloads/drivers.html/x.html"
        ));
        assert!(parse("https://example.com/feed", &body(&page())).is_empty());
    }

    #[test]
    fn systems_are_shortened() {
        assert_eq!(short_system("Windows 11 - 64-Bit Edition"), "Windows 11");
        assert_eq!(short_system("RHEL x86 64-Bit"), "RHEL");
        assert_eq!(short_system("Ubuntu x86 64-Bit"), "Ubuntu");
        assert_eq!(short_system("Linux"), "Linux");
    }
}
