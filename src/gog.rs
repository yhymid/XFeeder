//! The game that GOG gives away on its front page, for two or three days a
//! few times a year. It is not in the store's catalog, where it keeps its
//! price (Memoria on 2026-12-26: 6.39 zł there, free on the front page), so
//! the catalog's list of free games said nothing for all of them.
//!
//! The front page is made of sections. One request names them, another one
//! gives what is in the giveaway's; both together are 3 KB:
//!
//! ```text
//! https://sections.gog.com/v1/pages/2f?countryCode=PL&locale=pl-PL&currencyCode=PLN
//! https://sections.gog.com/v1/pages/2f/sections/<sectionId>?…
//! ```
//!
//! They are asked for the giveaway alone (`https://www.gog.com/#giveaway`),
//! and next to the catalog when that is asked for free games
//! (`free_games.rs`; `#catalog` behind its address: without them).

use serde_json::{Value, json};
use url::Url;

use crate::js::{self, get, path};
use crate::words::pick;

const PAGE: &str = "https://sections.gog.com/v1/pages/2f";

/// What to ask for.
pub struct Ask {
    /// The catalog, when it is wanted, too.
    pub catalog: Option<String>,
    /// The sections of the front page.
    pub sections: String,
    query: String,
}

/// What the address of a source asks for, if that is the giveaway.
pub fn ask(url: &str) -> Option<Ask> {
    let address = Url::parse(url).ok().filter(|url| url.scheme() == "https")?;
    let said = |name: &str| {
        let mut pairs = address.query_pairs();
        let found = pairs.find(|(key, _)| key == name);
        found.map(|(_, value)| value.into_owned())
    };
    let catalog = match address.host_str()? {
        "www.gog.com" | "gog.com" if address.fragment() == Some("giveaway") => None,
        "catalog.gog.com" if address.path() == "/v1/catalog" && address.fragment().is_none() => {
            let free = said("price").is_some_and(|price| price == "between:0,0")
                && said("discounted").is_some_and(|only| only == "eq:true");
            if !free {
                return None;
            }
            Some(url.to_string())
        }
        _ => return None,
    };
    let plain = |value: &String| value.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-');
    let or = |name: &str, usual: &'static str| {
        said(name)
            .filter(|value| !value.is_empty() && plain(value))
            .unwrap_or_else(|| usual.to_string())
    };
    let query = format!(
        "countryCode={}&locale={}&currencyCode={}",
        or("countryCode", pick("US", "PL")),
        or("locale", pick("en-US", "pl-PL")),
        or("currencyCode", pick("USD", "PLN")),
    );
    Some(Ask {
        catalog,
        sections: format!("{PAGE}?{query}"),
        query,
    })
}

impl Ask {
    /// The address of the giveaway's section, when the front page has one.
    pub fn giveaway(&self, sections: &str) -> Option<String> {
        let page: Value = serde_json::from_str(sections).ok()?;
        let sections = get(&page, "sections").as_array()?;
        let giveaway = |section: &&Value| get(section, "sectionType") == "GIVEAWAY_SECTION";
        let id = js::trimmed_str(get(sections.iter().find(giveaway)?, "sectionId"))?;
        let plain = id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        plain.then(|| format!("{PAGE}/sections/{id}?{}", self.query))
    }
}

/// The catalog's answer with the giveaway in it, for the parser.
pub fn joined(catalog: Option<&str>, giveaway: Option<&str>) -> Option<String> {
    let mut all: Value = match catalog {
        Some(catalog) => serde_json::from_str(catalog).ok()?,
        None => json!({ "products": [] }),
    };
    let giveaway = giveaway.and_then(|said| serde_json::from_str(said).ok());
    all.as_object_mut()?
        .insert("giveaway".into(), giveaway.unwrap_or(Value::Null));
    Some(all.to_string())
}

/// The entry of the giveaway in an answer that has one ([`joined`]). It is
/// claimed on the front page; the game's own page is what it is known by.
pub fn giveaway(json: &Value, now: i64) -> Option<Value> {
    let said = path(json, &["giveaway", "properties"]);
    let game = get(said, "product");
    let text = |name: &str| js::trimmed_str(get(game, name)).map(str::to_string);
    let (id, title, slug) = (text("id")?, text("title")?, text("slug")?);
    let end = js::trimmed_str(get(said, "endDate")).and_then(crate::text::parse_date_str);
    let end = end.map(|end| end.timestamp());
    if end.is_some_and(|end| end <= now) {
        return None;
    }
    let names = |list: &str, most: usize| {
        let list = get(game, list).as_array().into_iter().flatten();
        let names = list.filter_map(|one| js::trimmed_str(get(one, "name")));
        names.take(most).collect::<Vec<_>>().join(", ")
    };
    let systems = get(game, "operatingSystems").as_array();
    let systems = systems.into_iter().flatten().filter_map(Value::as_str);
    let systems = systems.map(|name| match name {
        "windows" => "Windows",
        "osx" => "macOS",
        "linux" => "Linux",
        other => other,
    });
    let systems = systems.collect::<Vec<_>>().join(", ");
    let stars = get(game, "reviewsRating").as_f64().map(|tens| tens / 10.0);
    let stars = stars.filter(|stars| *stars > 0.0).map(|stars| {
        let shown = format!("{stars:.1}/5");
        match pick("", "pl") {
            "" => shown,
            _ => shown.replace('.', ","),
        }
    });
    let mut about = vec![names("tags", 5)];
    if !systems.is_empty() {
        about.push(format!("**{}:** {systems}", pick("Runs on", "System")));
    }
    about.extend(stars.map(|stars| format!("**{}:** {stars}", pick("Rating", "Ocena"))));
    about.retain(|line| !line.is_empty());
    let kind = text("productType").unwrap_or_default();
    let day = end.map_or(String::new(), |end| format!(":{end}"));
    let mut entry = crate::free_games::entry(
        format!("gog:{id}{day}"),
        title,
        "https://www.gog.com/#giveaway".into(),
        &about.join("\n"),
        text("coverHorizontal"),
        Value::Null,
        json!({ "status": "Free now", "starts": Value::Null,
                "until": end.map_or(Value::Null, crate::free_games::iso),
                "price": js::trimmed_str(path(game, &["price", "base"])) }),
        crate::free_games::with_dlc(vec!["Free now".into(), "GOG".into()], kind == "dlc"),
    );
    entry["identityKey"] = json!(format!("https://www.gog.com/en/game/{slug}"));
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = "https://catalog.gog.com/v1/catalog?limit=48&price=between:0,0&discounted=eq:true&productType=in:game,pack,dlc&countryCode=PL&locale=en-US&currencyCode=PLN&order=desc:trending&page=1";

    /// Memoria on 2026-12-26, shortened.
    const SECTION: &str = r#"{"properties":{"endDate":"2026-12-28T16:00:59.000+02:00","product":{"id":"1207659803","title":"Memoria",
        "coverHorizontal":"https:\/\/images.gog-statics.com\/8cd8.png","slug":"memoria","productType":"game","releaseDate":"2013.08.30",
        "operatingSystems":["windows","osx"],"tags":[{"name":"Przygodowa","slug":"adventure"},{"name":"Fantasy","slug":"fantasy"}],
        "reviewsRating":44,"reviewsCount":458,"price":{"base":"63,99 zł","final":"6,39 zł","discount":"-90%"}}},"colors":[]}"#;

    #[test]
    fn what_an_address_asks_for() {
        let both = ask(CATALOG).unwrap();
        assert_eq!(both.catalog.as_deref(), Some(CATALOG));
        assert_eq!(
            both.sections,
            "https://sections.gog.com/v1/pages/2f?countryCode=PL&locale=en-US&currencyCode=PLN"
        );
        for alone in [
            "https://www.gog.com/#giveaway",
            "https://www.gog.com/en#giveaway",
        ] {
            let alone = ask(alone).unwrap();
            assert_eq!(alone.catalog, None);
            assert!(
                alone
                    .sections
                    .ends_with("?countryCode=US&locale=en-US&currencyCode=USD")
            );
        }
        let polish = crate::words::in_polish(|| ask("https://www.gog.com/#giveaway").unwrap());
        assert!(
            polish
                .sections
                .ends_with("?countryCode=PL&locale=pl-PL&currencyCode=PLN")
        );
        for other in [
            &format!("{CATALOG}#catalog"),
            &format!("{CATALOG}#sales=50"),
            &CATALOG.replace("between:0,0", "between:0,40"),
            "https://catalog.gog.com/v1/catalog?query=like:witcher",
            "https://www.gog.com/en/game/memoria",
            "https://www.gog.com/",
            "https://example.com/#giveaway",
        ] {
            assert!(ask(other).is_none(), "{other}");
        }
    }

    #[test]
    fn the_section_of_the_giveaway() {
        let ask = ask(CATALOG).unwrap();
        let page = |sections: Value| json!({ "config": {}, "sections": sections }).to_string();
        let with = page(json!([
            { "sectionId": "530a9d97-d94f", "sectionType": "TAKEOVER_SECTION" },
            { "sectionId": "5fc1d634-cb15-4288", "sectionType": "GIVEAWAY_SECTION" },
        ]));
        assert_eq!(
            ask.giveaway(&with).as_deref(),
            Some(
                "https://sections.gog.com/v1/pages/2f/sections/5fc1d634-cb15-4288?countryCode=PL&locale=en-US&currencyCode=PLN"
            )
        );
        for none in [
            page(json!([{ "sectionId": "1", "sectionType": "NEWS_SECTION" }])),
            page(json!([{ "sectionId": "../../x", "sectionType": "GIVEAWAY_SECTION" }])),
            "<html>".into(),
        ] {
            assert_eq!(ask.giveaway(&none), None, "{none}");
        }
    }

    #[test]
    fn a_game_on_the_front_page() {
        let catalog = r#"{"pages":1,"products":[{"id":"7","title":"Seven"}]}"#;
        let all = joined(Some(catalog), Some(SECTION)).unwrap();
        let all: Value = serde_json::from_str(&all).unwrap();
        assert_eq!(all["products"][0]["title"], "Seven");
        let now = 1_798_250_000;
        let entry = crate::words::in_polish(|| giveaway(&all, now)).unwrap();
        assert_eq!(entry["title"], "Memoria");
        assert_eq!(entry["link"], "https://www.gog.com/#giveaway");
        assert_eq!(entry["identityKey"], "https://www.gog.com/en/game/memoria");
        assert_eq!(entry["guid"], "gog:1207659803:1798466459");
        assert_eq!(
            entry["enclosure"],
            "https://images.gog-statics.com/8cd8.png"
        );
        assert_eq!(entry["categories"], json!(["Free now", "GOG"]));
        assert_eq!(
            entry["offer"],
            json!({ "status": "Free now", "starts": null, "until": "2026-12-28T14:00:59.000Z", "price": "63,99 zł" })
        );
        assert_eq!(
            entry["contentText"],
            "Przygodowa, Fantasy\n**System:** Windows, macOS\n**Ocena:** 4,4/5"
        );
        // GamerPower's entry on it is the same giveaway.
        let power = json!({ "title": "Memoria (GOG) Giveaway", "categories": ["Free now", "PC", "GOG", "DRM-Free"],
            "offer": { "status": "Free now" } });
        assert_eq!(
            crate::free_games::giveaway(&entry),
            crate::free_games::giveaway(&power)
        );
        // Over, or none.
        assert!(giveaway(&all, 1_798_466_459).is_none());
        let none = joined(None, None).unwrap();
        assert_eq!(none, r#"{"products":[],"giveaway":null}"#);
        assert!(giveaway(&serde_json::from_str(&none).unwrap(), now).is_none());
        assert_eq!(joined(Some("<html>"), None), None);
    }
}
