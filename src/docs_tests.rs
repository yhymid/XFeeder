//! What the documentation says is there: every module has its row in the
//! architecture page, every page its other language, and the examples that
//! people copy are ones that the program takes.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    std::fs::read_to_string(root().join(name)).unwrap()
}

fn files(folder: &str, ending: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root().join(folder)];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.to_string_lossy().ends_with(ending) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn every_module_has_a_row() {
    let pages = ["docs/architecture.md", "docs/architecture.pl.md"].map(|page| (page, read(page)));
    for file in files("src", ".rs") {
        let name = file.strip_prefix(root().join("src")).unwrap();
        let name = name.to_string_lossy().replace('\\', "/");
        if name.ends_with("tests.rs") {
            continue;
        }
        for (page, text) in &pages {
            assert!(text.contains(&format!("`{name}`")), "{name} in {page}");
        }
    }
}

#[test]
fn every_page_is_in_both_languages() {
    // (A report is of a day and stays as it was written.)
    let reports = ["BETA_SOURCE_AUDIT_", "RESEARCH_"];
    for page in files("docs", ".md") {
        let name = page.to_string_lossy().to_string();
        if reports.iter().any(|report| name.contains(report)) {
            continue;
        }
        let other = match name.strip_suffix(".pl.md") {
            Some(english) => format!("{english}.md"),
            None => format!("{}.pl.md", name.trim_end_matches(".md")),
        };
        assert!(Path::new(&other).exists(), "{other}");
    }
}

/// The address of each example and what stands in `JsonLists` for it.
#[test]
fn the_json_lists_to_copy() {
    for (page, word) in [
        ("docs/json-lists.md", "Address"),
        ("docs/json-lists.pl.md", "Adres"),
    ] {
        let text = read(page);
        let mut examples = 0;
        for part in text.split(&format!("{word}: `")).skip(1) {
            let address = part.split('`').next().unwrap();
            let block = part.split("```json\n").nth(1).unwrap();
            let block = block.split("```").next().unwrap();
            let lists: Value = serde_json::from_str(&format!("{{{block}}}")).unwrap();
            let config = json!({ "Settings": { "JsonLists": lists } });
            assert_eq!(crate::json_list::problems(&config), [""; 0], "{address}");
            assert!(
                crate::json_list::options(&config, address).is_some(),
                "{address} in {page}"
            );
            examples += 1;
        }
        assert_eq!(examples, 3, "{page}");
    }
}
