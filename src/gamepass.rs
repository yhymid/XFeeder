//! Xbox Game Pass lists: which games are added, coming soon or leaving.
//!
//! ```text
//! https://catalog.gamepass.com/sigls/v2?id=3fdd7f57-7092-4b65-bd40-5a9dac1b2b84&language=en-us&market=PL
//! ```
//!
//! A list ("sigl") answers a JSON array: the list itself first
//! (`{"siglId", "title": "Recently added", "description", …}`), then one
//! `{"id": "9N77PDNB7CWZ"}` per product, with no names and no dates. Names,
//! pictures, what a game is about and who made it come from Microsoft's
//! catalog (`displaycatalog`, the `details` template: 20 products per request,
//! 440 KB) and are kept in `gamepass.json` next to the cache, so a product is
//! looked up once. Without `language` in the address both are asked in the
//! language of the posts (`Settings.Language`). The
//! date of an entry is when XFeeder first saw the product on that list (the
//! catalog has no Game Pass date; its release date is the game's).
//!
//! An entry is identified by the list and the product (`gp:<list>:<id>`),
//! so a game that leaves "Recently added" and later shows up in "Leaving
//! soon" is a new post. Add-ons are on the lists too (the first "Recently
//! added" product on 17.12.2026 was a DLC) and get the `Add-on` category.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde_json::{Map, Value, json};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::js::get;

const CATALOG: &str = "https://displaycatalog.mp.microsoft.com/v7.0/products";
/// Products per catalog request.
const BATCH: usize = 20;
/// Products kept in `gamepass.json` (ids never change; the oldest go).
const MAX_PRODUCTS: usize = 5_000;
/// Picture order: a wide picture with the title, then without, then covers.
const PICTURES: [&str; 4] = ["TitledHeroArt", "SuperHeroArt", "BoxArt", "Poster"];

pub fn is_list(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.host_str() == Some("catalog.gamepass.com")
            && u.path().starts_with("/sigls/")
            && u.query_pairs().any(|(k, v)| k == "id" && !v.is_empty())
    })
}

pub struct Fetched {
    pub items: Vec<Value>,
    pub failure: Option<String>,
    pub cancelled: bool,
}

#[derive(Default)]
struct Saved {
    path: Option<PathBuf>,
    loaded: bool,
    /// `<id>|<language>|<market>` → `{title, image, addOn, about, by, at}`
    /// (`about` and `by` since December 2026).
    products: Map<String, Value>,
    /// `<list>:<id>` → first seen (ISO).
    seen: Map<String, Value>,
    /// list id → its title.
    lists: Map<String, Value>,
    /// Whether the file does not have all of this yet.
    changed: bool,
}

static SAVED: LazyLock<Mutex<Saved>> = LazyLock::new(|| Mutex::new(Saved::default()));

pub fn state_path(base: &Path) -> PathBuf {
    base.join("gamepass.json")
}

impl Saved {
    fn load(&mut self, path: &Path) {
        if self.loaded && self.path.as_deref() == Some(path) {
            return;
        }
        let raw = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .unwrap_or_default();
        let object = |key: &str| get(&raw, key).as_object().cloned().unwrap_or_default();
        self.products = object("products");
        self.seen = object("seen");
        self.lists = object("lists");
        self.path = Some(path.to_path_buf());
        self.loaded = true;
    }

    fn save(&mut self) -> std::io::Result<()> {
        let Some(path) = self.path.as_ref().filter(|_| self.changed) else {
            return Ok(());
        };
        if self.products.len() > MAX_PRODUCTS {
            let mut by_age: Vec<(String, String)> = self
                .products
                .iter()
                .map(|(k, v)| (crate::js::to_string_or_empty(get(v, "at")), k.clone()))
                .collect();
            by_age.sort();
            for (_, key) in by_age.iter().take(self.products.len() - MAX_PRODUCTS) {
                self.products.remove(key);
            }
        }
        let body = serde_json::to_vec(&json!({
            "version": 1,
            "products": self.products,
            "seen": self.seen,
            "lists": self.lists,
        }))
        .map_err(std::io::Error::other)?;
        crate::state::write_atomic(path, &body, 0o600)?;
        self.changed = false;
        Ok(())
    }
}

/// The list's id, title and product ids from a sigls answer.
fn read_list(body: &str) -> Result<(String, String, Vec<String>), String> {
    let value: Value =
        serde_json::from_str(body).map_err(|_| "the list answer is not JSON".to_string())?;
    let rows = value
        .as_array()
        .filter(|rows| !rows.is_empty())
        .ok_or("the list answer is not a JSON array")?;
    let head = &rows[0];
    let list = crate::js::to_string_or_empty(get(head, "siglId"));
    let title = crate::js::to_string_or_empty(get(head, "title"));
    if list.is_empty() {
        return Err("the list answer has no siglId".into());
    }
    let ids = rows[1..]
        .iter()
        .filter_map(|row| get(row, "id").as_str())
        .map(str::trim)
        .filter(|id| {
            !id.is_empty() && id.len() <= 20 && id.chars().all(|c| c.is_ascii_alphanumeric())
        })
        .map(str::to_ascii_uppercase)
        .collect();
    Ok((list, title, ids))
}

/// What a game is about: its short text, or the first paragraph of the long
/// one that is not a notice on games in the making.
fn about(local: &Value) -> String {
    const LONGEST: usize = 400;
    const NOTICES: [&str; 2] = ["This game is a work in progress", "Prace nad tą grą"];
    let field = |key: &str| get(local, key).as_str().unwrap_or("").trim();
    let long = field("ProductDescription").lines().map(str::trim);
    let mut long = long.filter(|line| {
        line.chars().count() >= 60 && !NOTICES.iter().any(|notice| line.starts_with(notice))
    });
    let text = match field("ShortDescription") {
        "" => long.next().unwrap_or(""),
        short => short,
    };
    let text = crate::js::collapse_ws(&crate::text::strip_html(text));
    let text = text.trim();
    if text.chars().count() <= LONGEST {
        return text.to_string();
    }
    let cut: String = text.chars().take(LONGEST).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(cut, _)| cut);
    format!("{}…", cut.trim_end_matches([',', '.', ' ', '–', '-']))
}

/// `{title, image, addOn, about, by}` per product id from a catalog answer.
fn read_products(body: &str) -> Vec<(String, Value)> {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    crate::xmltree::as_list(get(&value, "Products"))
        .into_iter()
        .filter_map(|product| {
            let id = get(product, "ProductId").as_str()?.to_ascii_uppercase();
            let local = crate::xmltree::as_list(get(product, "LocalizedProperties"))
                .into_iter()
                .next()?;
            let title = get(local, "ProductTitle").as_str()?.trim().to_string();
            if title.is_empty() {
                return None;
            }
            let images = crate::xmltree::as_list(get(local, "Images"));
            let image = PICTURES.iter().find_map(|purpose| {
                images
                    .iter()
                    .find(|i| get(i, "ImagePurpose").as_str() == Some(*purpose))
                    .and_then(|i| get(i, "Uri").as_str())
                    .map(|uri| {
                        if uri.starts_with("//") {
                            format!("https:{uri}")
                        } else {
                            uri.to_string()
                        }
                    })
            });
            let add_on = get(product, "ProductKind").as_str() == Some("Durable")
                || get(product, "ProductBSchema")
                    .as_str()
                    .is_some_and(|s| s.starts_with("ProductAddOn"));
            Some((
                id,
                json!({ "title": title, "image": image, "addOn": add_on, "about": about(local),
                        "by": get(local, "DeveloperName").as_str().unwrap_or("").trim() }),
            ))
        })
        .collect()
}

/// `xbox.com/<locale>/games/store/<slug>/<id>`: the store page (any slug
/// opens it; the title's words make the address readable).
fn store_link(title: &str, id: &str, language: &str) -> String {
    let locale = match language.split_once('-') {
        Some((lang, region)) => format!("{lang}-{}", region.to_ascii_uppercase()),
        None => language.to_string(),
    };
    let slug: String = title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() {
        "x".to_string()
    } else {
        slug
    };
    format!(
        "https://www.xbox.com/{locale}/games/store/{slug}/{}",
        id.to_ascii_lowercase()
    )
}

fn entry(
    list: &str,
    list_title: &str,
    id: &str,
    product: &Value,
    seen: &str,
    language: &str,
) -> Value {
    let title = crate::js::to_string_or_empty(get(product, "title"));
    let add_on = get(product, "addOn") == &Value::Bool(true);
    let shown = if list_title.is_empty() {
        "Game Pass"
    } else {
        list_title
    };
    let mut categories = vec![json!(shown), json!("Game Pass")];
    if add_on {
        categories.push(json!("Add-on"));
    }
    let text = if add_on {
        let note = crate::words::pick("an add-on: needs the game", "dodatek: wymaga gry");
        format!("Game Pass: {shown} ({note})")
    } else {
        format!("Game Pass: {shown}")
    };
    let about = get(product, "about").as_str().unwrap_or("");
    let (plain, marked) = match about.is_empty() || !crate::text::tidy() {
        true => (text.clone(), text),
        false => (
            format!("{text}\n{about}"),
            format!("{text}\n{}", crate::text::escape_markdown(about)),
        ),
    };
    let by = crate::js::trimmed_str(get(product, "by")).filter(|_| crate::text::tidy());
    let key = format!("gp:{list}:{id}");
    json!({
        "title": title,
        "link": store_link(&title, id, language),
        "contentSnippet": plain,
        "contentText": marked,
        "author": by,
        "isoDate": seen,
        "enclosure": get(product, "image"),
        "guid": key,
        "identityKey": key,
        "categories": categories,
    })
}

async fn get_json(url: &str, cancel: &CancellationToken) -> Result<String, String> {
    let response = crate::http::get(crate::http::Get {
        url,
        headers: vec![("Accept".into(), "application/json".into())],
        cancel,
        timeout_ms: Some(20_000),
        first: None,
    })
    .await
    .map_err(|e| crate::diag::sanitize_text(&e.to_string()))?;
    match response.status {
        200 => Ok(response.body),
        404 => Err("404 (the list id may have changed)".into()),
        status => Err(format!("HTTP {status}")),
    }
}

/// Entries of one list URL.
pub async fn fetch(base: &Path, url: &str, persist: bool, cancel: &CancellationToken) -> Fetched {
    fetch_from(base, url, CATALOG, persist, cancel).await
}

async fn fetch_from(
    base: &Path,
    url: &str,
    catalog: &str,
    persist: bool,
    cancel: &CancellationToken,
) -> Fetched {
    let failed = |failure: String| Fetched {
        items: Vec::new(),
        failure: Some(failure),
        cancelled: cancel.is_cancelled(),
    };
    let query: Map<String, Value> = url::Url::parse(url)
        .map(|u| {
            u.query_pairs()
                .map(|(k, v)| (k.into_owned(), json!(v.into_owned())))
                .collect()
        })
        .unwrap_or_default();
    let param = |key: &str, fallback: &str| {
        query
            .get(key)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .unwrap_or(fallback)
            .to_string()
    };
    let own = crate::words::pick("en-us", "pl-pl");
    let (language, market) = (param("language", own), param("market", "US"));
    let asked = match query.contains_key("language") {
        true => url.to_string(),
        false => format!("{url}&language={language}"),
    };
    let body = match get_json(&asked, cancel).await {
        Ok(body) => body,
        Err(error) => return failed(format!("Game Pass list: {error}")),
    };
    let (list, list_title, ids) = match read_list(&body) {
        Ok(read) => read,
        Err(error) => return failed(format!("Game Pass list: {error}")),
    };
    let mut saved = SAVED.lock().await;
    saved.load(&state_path(base));
    if let Some(old) = saved.lists.get(&list).and_then(Value::as_str)
        && old != list_title
    {
        crate::warn!(
            "GamePass",
            "Game Pass list {list} is now titled \"{}\" (was \"{}\"): check that it is still the list you meant.",
            crate::diag::sanitize_text(&list_title),
            crate::diag::sanitize_text(old)
        );
    }
    if saved.lists.insert(list.clone(), json!(list_title)) != Some(json!(list_title)) {
        saved.changed = true;
    }
    let key = |id: &str| format!("{id}|{language}|{market}");
    let now = crate::text::now_iso();
    // A product the catalog did not name is asked for again a day later.
    let retry_after = (chrono::Utc::now() - chrono::Duration::hours(24)).timestamp_millis();
    let missing: Vec<String> = ids
        .iter()
        .filter(|id| match saved.products.get(&key(id)) {
            None => true,
            // Known since before it was asked what a game is about, and new
            // here: there will be a post.
            Some(product)
                if get(product, "about").is_null()
                    && get(product, "missing") != &Value::Bool(true) =>
            {
                !saved.seen.contains_key(&format!("{list}:{id}"))
            }
            Some(product) => {
                get(product, "missing") == &Value::Bool(true)
                    && crate::text::parse_date_str(&crate::js::to_string_or_empty(get(
                        product, "at",
                    )))
                    .is_none_or(|at| at.timestamp_millis() < retry_after)
            }
        })
        .cloned()
        .collect();
    let mut failure = None;
    for batch in missing.chunks(BATCH) {
        if cancel.is_cancelled() {
            return failed("cancelled".into());
        }
        let lookup = format!(
            "{catalog}?bigIds={}&market={}&languages={}&fieldsTemplate=details",
            batch.join(","),
            market,
            language
        );
        match get_json(&lookup, cancel).await {
            Ok(body) => {
                saved.changed = true;
                let found = read_products(&body);
                for id in batch {
                    match found.iter().find(|(f, _)| f == id) {
                        Some((_, product)) => {
                            let mut product = product.clone();
                            product["at"] = json!(now);
                            saved.products.insert(key(id), product);
                        }
                        // (Known from before: it keeps its name.)
                        None if saved.products.contains_key(&key(id))
                            && get(&saved.products[&key(id)], "title").is_string() =>
                        {
                            saved.products[&key(id)]["about"] = json!("");
                        }
                        None => {
                            crate::warn!(
                                "GamePass",
                                "The Microsoft catalog has no name for {id} ({market}); it is left out and asked for again tomorrow."
                            );
                            saved
                                .products
                                .insert(key(id), json!({ "missing": true, "at": now }));
                        }
                    }
                }
            }
            Err(error) => failure = Some(format!("Game Pass catalog: {error}")),
        }
    }
    let mut items = Vec::new();
    for id in &ids {
        let Some(product) = saved
            .products
            .get(&key(id))
            .filter(|p| get(p, "missing") != &Value::Bool(true))
            .cloned()
        else {
            continue;
        };
        let seen_key = format!("{list}:{id}");
        saved.changed |= !saved.seen.contains_key(&seen_key);
        let seen = saved
            .seen
            .entry(seen_key)
            .or_insert_with(|| json!(now))
            .as_str()
            .unwrap_or(&now)
            .to_string();
        items.push(entry(&list, &list_title, id, &product, &seen, &language));
    }
    if persist && let Err(error) = saved.save() {
        crate::warn!("GamePass", "cannot save gamepass.json: {error}");
    }
    Fetched {
        items,
        failure,
        cancelled: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shapes seen on 17.12.2026 (sigls "Recently added", PL; one
    /// catalog product with the `browse` template), trimmed.
    const LIST: &str = r#"[{"siglId":"3fdd7f57-7092-4b65-bd40-5a9dac1b2b84","title":"Recently added","description":"With games added all the time…","requiresShuffling":"False","imageUrl":"https://cms-assets.xboxservices.com/x.png"},{"id":"9N77PDNB7CWZ"},{"id":"9msvgc96bbhp"},{"id":"bad id"},{"id":"9UNKNOWN0000"}]"#;
    const CATALOG_ANSWER: &str = r#"{"Products":[{"ProductBSchema":"ProductAddOn;3","ProductId":"9N77PDNB7CWZ","ProductFamily":"Games","ProductKind":"Durable","LocalizedProperties":[{"ProductTitle":"Starfield: Shattered Space","Images":[{"ImagePurpose":"Poster","Uri":"//store-images.s-microsoft.com/image/poster"},{"ImagePurpose":"SuperHeroArt","Uri":"//store-images.s-microsoft.com/image/hero"}]}]},{"ProductBSchema":"ProductGame;3","ProductId":"9MSVGC96BBHP","ProductKind":"Game","LocalizedProperties":[{"ProductTitle":"Some Game","DeveloperName":"Some Studio","ShortDescription":"","ProductDescription":"This game is a work in progress. It may or may not change over time.\n\nWrite *poems* for your crush and erase any mistakes along the way to the end.\n\nMore.","Images":[{"ImagePurpose":"TitledHeroArt","Uri":"https://store-images.s-microsoft.com/image/titled"}]}]}]}"#;

    #[test]
    fn lists_and_products_are_read() {
        let (list, title, ids) = read_list(LIST).unwrap();
        assert_eq!(list, "3fdd7f57-7092-4b65-bd40-5a9dac1b2b84");
        assert_eq!(title, "Recently added");
        assert_eq!(ids, ["9N77PDNB7CWZ", "9MSVGC96BBHP", "9UNKNOWN0000"]);
        assert!(read_list("[]").is_err());
        assert!(read_list(r#"{"a":1}"#).is_err());
        let products = read_products(CATALOG_ANSWER);
        assert_eq!(products.len(), 2);
        assert_eq!(products[0].1["title"], "Starfield: Shattered Space");
        assert_eq!(
            products[0].1["image"],
            "https://store-images.s-microsoft.com/image/hero"
        );
        assert_eq!(products[0].1["addOn"], true);
        assert_eq!(products[1].1["addOn"], false);
        assert_eq!(products[0].1["about"], "");
        let said = "Write *poems* for your crush and erase any mistakes along the way to the end.";
        assert_eq!(products[1].1["about"], said);
        let long = json!({ "ShortDescription": "word ".repeat(200) });
        let cut = about(&long);
        assert!(
            cut.ends_with("word…") && cut.chars().count() <= 400,
            "{cut}"
        );
        let post = entry(
            "l",
            "Recently added",
            "9MSVGC96BBHP",
            &products[1].1,
            "",
            "en-us",
        );
        assert_eq!(
            post["contentText"],
            "Game Pass: Recently added\nWrite \\*poems\\* for your crush and erase any mistakes along the way to the end."
        );
        assert_eq!(
            post["contentSnippet"],
            format!("Game Pass: Recently added\n{said}")
        );
        assert_eq!(post["author"], "Some Studio");
        // Saved by 3.1, without what it is about.
        let old = json!({ "title": "Old", "image": null, "addOn": false });
        let post = entry("l", "Leaving soon", "A", &old, "", "en-us");
        assert_eq!(post["contentText"], "Game Pass: Leaving soon");
        assert_eq!(post["author"], Value::Null);
        assert_eq!(
            products[1].1["image"],
            "https://store-images.s-microsoft.com/image/titled"
        );
        assert_eq!(
            store_link("Starfield: Shattered Space", "9N77PDNB7CWZ", "en-us"),
            "https://www.xbox.com/en-US/games/store/starfield-shattered-space/9n77pdnb7cwz"
        );
        assert!(is_list(
            "https://catalog.gamepass.com/sigls/v2?id=3fdd7f57-7092-4b65-bd40-5a9dac1b2b84&language=en-us&market=PL"
        ));
        assert!(!is_list("https://catalog.gamepass.com/sigls/v2"));
        assert!(!is_list("https://example.com/sigls/v2?id=x"));
    }

    #[tokio::test]
    async fn a_list_becomes_entries_with_names_from_the_catalog() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log = requests.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let mut request = vec![0u8; 8192];
                let n = socket.read(&mut request).await.unwrap_or(0);
                let line = String::from_utf8_lossy(&request[..n])
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string();
                let body = if line.contains("/sigls/") {
                    LIST
                } else {
                    CATALOG_ANSWER
                };
                log.lock().unwrap().push(line);
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        let dir = std::env::temp_dir().join(format!("xfeeder-gamepass-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let url = format!("http://{addr}/sigls/v2?id=3fdd&language=en-us&market=PL");
        let catalog = format!("http://{addr}/v7.0/products");
        let cancel = CancellationToken::new();
        let first = fetch_from(&dir, &url, &catalog, true, &cancel).await;
        assert!(first.failure.is_none(), "{:?}", first.failure);
        let titles: Vec<&str> = first
            .items
            .iter()
            .map(|i| i["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles, ["Starfield: Shattered Space", "Some Game"]);
        assert_eq!(
            first.items[0]["identityKey"],
            "gp:3fdd7f57-7092-4b65-bd40-5a9dac1b2b84:9N77PDNB7CWZ"
        );
        assert_eq!(
            first.items[0]["categories"],
            json!(["Recently added", "Game Pass", "Add-on"])
        );
        // The second check asks only for the list: names are kept, and so is
        // the first-seen date. Nothing is new, so nothing is written.
        let file = state_path(&dir);
        let written = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        let second = fetch_from(&dir, &url, &catalog, true, &cancel).await;
        assert!(!file.exists());
        std::fs::write(&file, written).unwrap();
        assert_eq!(second.items[0]["isoDate"], first.items[0]["isoDate"]);
        let lines = requests.lock().unwrap().clone();
        assert_eq!(
            lines.iter().filter(|l| l.contains("bigIds=")).count(),
            1,
            "{lines:?}"
        );
        assert!(lines.iter().any(|l| l.contains(
            "bigIds=9N77PDNB7CWZ,9MSVGC96BBHP,9UNKNOWN0000&market=PL&languages=en-us&fieldsTemplate=details"
        )));
        // The product the catalog does not know is left out, not a failure,
        // and not asked for again the same day.
        assert!(second.failure.is_none());
        assert_eq!(second.items.len(), 2);
        let saved: Value =
            serde_json::from_slice(&std::fs::read(state_path(&dir)).unwrap()).unwrap();
        assert_eq!(
            saved["lists"]["3fdd7f57-7092-4b65-bd40-5a9dac1b2b84"],
            "Recently added"
        );
        // A product that an older version saved, new on this list, is asked
        // for once more; one that is on it already is not.
        {
            let mut saved = SAVED.lock().await;
            for product in saved.products.values_mut() {
                product.as_object_mut().unwrap().remove("about");
            }
            let key = "3fdd7f57-7092-4b65-bd40-5a9dac1b2b84:9MSVGC96BBHP";
            saved.seen.remove(key).unwrap();
        }
        let third = fetch_from(&dir, &url, &catalog, true, &cancel).await;
        assert!(
            third.items[1]["contentText"]
                .as_str()
                .unwrap()
                .contains("poems")
        );
        let lines = requests.lock().unwrap().clone();
        assert!(
            lines.iter().any(|l| l.contains("bigIds=9MSVGC96BBHP&")),
            "{lines:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
