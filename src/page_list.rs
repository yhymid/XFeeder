//! Pages without a feed that say what they show in the words of schema.org
//! (`ld.rs`, `Settings.PageLists`): lists of ads, flats, goods, events,
//! films, and the one thing that a shop's page sells.
//!
//! ```text
//! https://www.olx.pl/elektronika/gry-konsole/q-steam-deck/?search[order]=created_at:desc#max=1500
//! https://allegrolokalnie.pl/oferty/q/steam%20deck
//! https://gratka.pl/nieruchomosci/mieszkania/krakow
//! https://www.eventbrite.com/d/poland--gda%C5%84sk/events/
//! https://www.morele.net/kategoria/dyski-ssd-518/#prices
//! https://www.morele.net/dysk-ssd-lexar-nm790-2tb-…-12848184/
//! ```
//!
//! No selectors that break with the next design (`HtmlLists`), and the same
//! form on all sites. A page that names a feed is read by that, as before.
//!
//! After `#`, separated by commas: `max=1500` and `min=200` leave out what
//! costs more or less, `prices` posts a thing again when its price changes,
//! `list` takes the list of a page that is about one thing, and `links` its
//! links (`page_links.rs`), which are also what is read of a page that says
//! nothing and has no feed. Any of them reads the page also where it names a
//! feed.
//!
//! The page of one thing is an entry with its price, and a new one when the
//! price changes, when it is sold out or there again (`price::changed`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use scraper::{ElementRef, Html, Selector};
use serde_json::{Map, Value, json};
use url::Url;

use crate::js::{self, get, path};
use crate::ld::{self, address, first, name, text};
use crate::price::{self, Price};
use crate::words::pick;

/// Fewer things are no list (three offers next to an article).
const LEAST: usize = 3;
/// At most this many entries from one page.
const MAX_ITEMS: usize = 200;
/// How deep the data is looked through.
const DEEP: usize = 12;
/// A list this long goes on on another page.
const PAGE: usize = 15;

/// How an entry was read (`json_list::since`): what a feed of the page has,
/// when it is read by one some day, counts as seen.
const LIST: &str = "page";
const PRODUCT: &str = "product";

/// `Settings.PageLists` (on unless `false`).
pub fn enabled(root: &Value) -> bool {
    get(get(root, "Settings"), "PageLists") != &json!(false)
}

/// What stands after `#`.
#[derive(Default)]
struct Asked {
    max: Option<f64>,
    min: Option<f64>,
    /// The smallest change of a price that is news, in per cent.
    step: Option<f64>,
    prices: bool,
    list: bool,
    links: bool,
}

impl Asked {
    fn of(url: &str) -> Asked {
        let mut asked = Asked::default();
        let fragment = url.split_once('#').map_or("", |(_, fragment)| fragment);
        let price = |said: &str| price::number(&json!(crate::text::percent_decode_lossy(said)));
        for word in fragment.split([',', '&']).map(str::trim) {
            match word.split_once('=') {
                Some(("max", said)) => asked.max = price(said),
                Some(("min", said)) => asked.min = price(said),
                Some(("step", said)) => asked.step = price(said),
                None if word == "prices" => asked.prices = true,
                None if word == "list" => asked.list = true,
                None if word == "links" => asked.links = true,
                _ => {}
            }
        }
        asked
    }

    fn any(&self) -> bool {
        let numbers = [self.max, self.min, self.step];
        numbers.iter().any(Option::is_some) || self.prices || self.list || self.links
    }

    /// Notes of an entry at this price what the address wants.
    fn mark(&self, entry: &mut Value, amount: Option<f64>) {
        if let Some(step) = self.step {
            entry[price::STEP] = json!(step / 100.0);
        }
        // Too dear: seen, but not posted before it is cheap enough.
        if !self.wants(amount) {
            entry[price::BEYOND] = json!(true);
            entry["oldEntry"] = json!(true);
        }
    }

    /// Whether something at this price is wanted.
    fn wants(&self, amount: Option<f64>) -> bool {
        self.max.is_none_or(|max| amount.is_some_and(|a| a <= max))
            && self.min.is_none_or(|min| amount.is_some_and(|a| a >= min))
    }
}

/// Whether the page itself is asked for, also where it names a feed.
pub fn asked(url: &str) -> bool {
    Asked::of(url).any()
}

/// Whether the links of the page are asked for (`page_links.rs`).
pub fn asks_links(url: &str) -> bool {
    Asked::of(url).links
}

/// The way in which entries were read, if by this module.
fn way(entries: &[Value]) -> Option<&str> {
    let way = entries.iter().find_map(|e| js::trimmed_str(&e["way"]))?;
    [LIST, PRODUCT].contains(&way).then_some(way)
}

/// Whether these entries say what something costs now: the page of one thing,
/// or a list whose prices are asked for.
pub fn tells_prices(url: &str, entries: &[Value]) -> bool {
    way(entries).is_some_and(|way| way == PRODUCT || Asked::of(url).prices)
}

/// Whether an entry is one of the things on a page's list.
pub fn is_of_list(entry: &Value) -> bool {
    entry["way"] == LIST
}

/// Whether these are entries of a page: each has an address and no two ads
/// are the same for having one title (`MovedEntries`).
pub fn are_read(entries: &[Value]) -> bool {
    way(entries).is_some()
}

/// What an element of a list is: `{"item": {…}}` and `{"itemOffered": {…}}`
/// with what the outer one says and the inner one does not.
fn thing(element: &Value) -> Option<Cow<'_, Value>> {
    let own = element.as_object()?;
    for inner in ["item", "itemOffered"] {
        match own.get(inner) {
            Some(Value::Object(item)) => {
                let mut item: Map<String, Value> = item.clone();
                for (key, value) in own.iter().filter(|(key, _)| *key != inner) {
                    if !item.contains_key(key) {
                        item.insert(key.clone(), value.clone());
                    }
                }
                return Some(Cow::Owned(Value::Object(item)));
            }
            Some(Value::String(address)) => {
                let mut item = own.clone();
                item.insert("url".into(), json!(address));
                return Some(Cow::Owned(Value::Object(item)));
            }
            _ => {}
        }
    }
    Some(Cow::Borrowed(element))
}

/// Things that are no entries of a list: the way to the page, its menu, its
/// questions and answers, whose it is and where.
fn is_entry(thing: &Value) -> bool {
    const NONE: [&str; 21] = [
        "BreadcrumbList",
        "SiteNavigationElement",
        "WPHeader",
        "WPFooter",
        "WebSite",
        "WebPage",
        "ImageObject",
        "Question",
        "Answer",
        "Review",
        "Comment",
        "HowToStep",
        "Person",
        "Brand",
        "ContactPoint",
        "Place",
        "City",
        "Country",
        "AdministrativeArea",
        "OnlineStore",
        "OfferCatalog",
    ];
    let kinds = ld::kinds(thing);
    !kinds.iter().any(|kind| {
        NONE.contains(kind) || kind.ends_with("Organization") || kind.ends_with("Business")
    }) && address(thing).is_some()
        && (kinds == [BARE] || !name(thing).is_empty())
}

/// What a list of addresses alone consists of (`{"@type": "ListItem", "url":
/// "…"}`): the names stand in the links of the page.
const BARE: &str = "ListItem";

/// What the links of a page to these addresses say: a heading in one, else
/// the longest text that is not a whole card, else what stands for a picture.
fn names_of_links(source: &str, base: &Url, wanted: &HashSet<&str>) -> HashMap<String, String> {
    static LINK: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse("a[href]").expect("static selector"));
    static HEADING: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse("h1, h2, h3, h4, h5, h6").expect("static selector"));
    static PICTURE: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse("img[alt]").expect("static selector"));
    const CARD: usize = 200;
    let mut names: HashMap<String, (u8, String)> = HashMap::new();
    for link in Html::parse_document(source).select(&LINK) {
        let to = link.attr("href").and_then(|to| base.join(to.trim()).ok());
        let Some(to) = to
            .map(String::from)
            .filter(|to| wanted.contains(to.as_str()))
        else {
            continue;
        };
        let said = |element: ElementRef| text(&json!(element.text().collect::<String>()));
        let attr = |element: ElementRef, name: &str| text(&json!(element.attr(name)));
        let picture = link.select(&PICTURE).next();
        let candidates = [
            (3, link.select(&HEADING).next().map(said)),
            (2, Some(said(link)).filter(|text| text.len() <= CARD)),
            (1, Some(attr(link, "title"))),
            (1, picture.map(|picture| attr(picture, "alt"))),
        ];
        for (rank, name) in candidates {
            let Some(name) = name.filter(|name| name.chars().count() > 2) else {
                continue;
            };
            let better = names
                .get(&to)
                .is_none_or(|(had, text)| (rank, name.len()) > (*had, text.len()));
            if better {
                names.insert(to.clone(), (rank, name));
            }
        }
    }
    let names = names.into_iter().map(|(to, (_, name))| (to, name));
    names.collect()
}

/// All lists in the data, the longest first. Things that stand alone, one in
/// a script each, are a list together.
fn lists<'a>(value: &'a Value, deep: usize, found: &mut Vec<Vec<Cow<'a, Value>>>) {
    if deep > DEEP || ld::is(value, &["BreadcrumbList"]) {
        return;
    }
    match value {
        Value::Array(list) => {
            let things = list.iter().filter_map(thing);
            let things: Vec<Cow<Value>> = things.filter(|thing| is_entry(thing)).collect();
            if !things.is_empty() {
                found.push(things);
            }
            for value in list {
                lists(value, deep + 1, found);
            }
        }
        Value::Object(map) => {
            // (What a shop shows next to a thing.)
            const BESIDE: [&str; 6] = [
                "isRelatedTo",
                "isSimilarTo",
                "isVariantOf",
                "hasVariant",
                "review",
                "mentions",
            ];
            let parts = map
                .iter()
                .filter(|(key, _)| !BESIDE.contains(&key.as_str()));
            for (_, value) in parts {
                lists(value, deep + 1, found);
            }
        }
        _ => {}
    }
}

/// (Xbox writes the numbers of its games in small letters or in capitals.)
fn same_page(a: &Url, b: &Url) -> bool {
    let path = |url: &Url| url.path().trim_end_matches('/').to_ascii_lowercase();
    path(a) == path(b)
}

/// The longest list of the page, of things of one kind, with their addresses.
fn longest<'a>(all: &'a [Value], base: &Url, source: &str) -> Vec<(String, Cow<'a, Value>)> {
    let mut found = Vec::new();
    for value in all {
        lists(value, 0, &mut found);
    }
    // (Songkick has a script with a list of one for each concert.)
    let alone = all.iter().flat_map(|value| match value {
        Value::Array(list) => list.iter().collect(),
        value => vec![value],
    });
    let alone = alone.filter(|value| is_entry(value)).map(Cow::Borrowed);
    found.push(alone.collect());
    let mut best = Vec::new();
    for things in found {
        // (A `@graph` holds all that a page knows, one next to the other.)
        let kind = |thing: &Value| ld::kinds(thing).first().unwrap_or(&"").to_string();
        let mut kinds: HashMap<String, usize> = HashMap::new();
        for thing in &things {
            *kinds.entry(kind(thing)).or_default() += 1;
        }
        let most = kinds.values().max().copied().unwrap_or(0);
        let of = things.iter().map(|thing| kind(thing));
        let of = of.into_iter().find(|kind| kinds[kind] == most);
        let mut seen = HashSet::new();
        let things: Vec<(String, Cow<Value>)> = things
            .into_iter()
            .filter(|thing| Some(kind(thing)) == of)
            .filter_map(|thing| {
                let link = base.join(address(&thing)?).ok()?;
                // (The page itself is no entry of it.)
                let itself = same_page(&link, base) && link.query() == base.query();
                (!itself).then(|| (link.to_string(), thing))
            })
            .filter(|(link, _)| seen.insert(link.clone()))
            .collect();
        // Of lists as long, the first.
        if things.len() > best.len() {
            best = things;
        }
    }
    let bare = |thing: &Value| name(thing).is_empty();
    if best.len() < LEAST || !best.iter().any(|(_, thing)| bare(thing)) {
        return best;
    }
    let wanted = best.iter().map(|(link, _)| link.as_str()).collect();
    let names = names_of_links(source, base, &wanted);
    let named = best.into_iter().filter_map(|(link, thing)| {
        if !bare(&thing) {
            return Some((link, thing));
        }
        let mut thing = thing.into_owned();
        thing["name"] = json!(names.get(&link)?);
        Some((link, Cow::Owned(thing)))
    });
    named.collect()
}

/// What a page is about, when that is one thing with a price or a version.
fn product<'a>(all: &'a [Value], base: &Url, source: &str) -> Option<&'a Value> {
    const KINDS: [&str; 12] = [
        "Product",
        "ProductGroup",
        "IndividualProduct",
        "ProductModel",
        "SoftwareApplication",
        "MobileApplication",
        "WebApplication",
        "VideoGame",
        "Game",
        "Book",
        "Car",
        "Vehicle",
    ];
    fn walk<'a>(value: &'a Value, deep: usize, found: &mut Vec<&'a Value>) {
        match value {
            Value::Array(list) if deep < DEEP => {
                list.iter().for_each(|value| walk(value, deep + 1, found));
            }
            Value::Object(_) if ld::is(value, &KINDS) => found.push(value),
            Value::Object(_) if deep < DEEP => {
                for part in ["@graph", "mainEntity"] {
                    walk(get(value, part), deep + 1, found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    all.iter().for_each(|value| walk(value, 0, &mut found));
    let named = crate::og_image::metas(source, &["og:url"]).into_iter();
    let named = named.chain(crate::og_image::canonical(source));
    let named: Vec<Url> = named.filter_map(|page| base.join(&page).ok()).collect();
    // Its own address: that of the page, or a mark of the site
    // ("https://shop.example/#product-1").
    let own = |thing: &Value| {
        let Some(address) = address(thing).and_then(|address| base.join(address).ok()) else {
            return Some(false);
        };
        let page =
            same_page(&address, base) || named.iter().any(|named| same_page(named, &address));
        (page || address.path() == "/").then_some(page)
    };
    let sold = found.into_iter().filter(|thing| {
        !name(thing).is_empty() && (price::of(thing, None).is_some() || !version(thing).is_empty())
    });
    let mut sold: Vec<(bool, &Value)> = sold
        .filter_map(|thing| Some((own(thing)?, thing)))
        .collect();
    sold.sort_by_key(|(page, _)| !page);
    let (page, thing) = *sold.first()?;
    // Several without an address are a list of its own kind.
    let same = |other: &(bool, &Value)| name(other.1) == name(thing);
    (page || sold.iter().all(same)).then_some(thing)
}

fn version(thing: &Value) -> String {
    text(get(thing, "softwareVersion"))
}

/// The variant that the address names (`?variant=42988808536284`).
fn variant(base: &Url) -> Option<String> {
    let mut query = base.query_pairs();
    query
        .find(|(key, _)| key == "variant")
        .map(|(_, value)| value.into_owned())
}

/// Where a thing is: the town of an ad, a flat, an event.
fn place(thing: &Value) -> String {
    let offer = first(get(thing, "offers"));
    let mut said: Vec<String> = Vec::new();
    for place in [
        get(thing, "areaServed"),
        get(offer, "areaServed"),
        first(get(thing, "location")),
        first(get(thing, "jobLocation")),
        get(thing, "availableAtOrFrom"),
        get(offer, "availableAtOrFrom"),
        thing,
    ] {
        let own = match std::ptr::eq(place, thing) {
            true => String::new(),
            false => text(get(place, "name")),
        };
        let town = text(path(place, &["address", "addressLocality"]));
        for part in [own, town] {
            if !part.is_empty() && !said.iter().any(|said| said.contains(&part)) {
                said.push(part);
            }
        }
        if !said.is_empty() {
            break;
        }
    }
    said.join(", ")
}

fn picture(thing: &Value, base: &Url) -> Option<String> {
    let picture = base.join(&ld::picture(thing)?).ok()?;
    matches!(picture.scheme(), "http" | "https").then(|| picture.to_string())
}

/// A day or a time, not a year alone.
fn time(value: &Value) -> Option<String> {
    let text = js::trimmed_str(value).filter(|text| text.len() >= 10)?;
    // (Noon of a day is that day for most readers.)
    let noon = is_day(value).then(|| format!("{text}T12:00:00Z"));
    crate::text::parse_date_str(noon.as_deref().unwrap_or(text)).map(crate::text::iso)
}

/// "30 October 2027, 20:00": an hour without a zone is the one at the place.
fn local_time(value: &Value) -> Option<String> {
    let text = js::trimmed_str(value)?;
    let time = [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ]
    .iter()
    .find_map(|form| chrono::NaiveDateTime::parse_from_str(text, form).ok())?;
    let format = |pattern: &str| time.format(pattern).to_string();
    Some(crate::words::date(&time, format, "%-d %B %Y, %H:%M"))
}

/// "2026-12-25", without an hour.
fn is_day(value: &Value) -> bool {
    let text = js::trimmed_str(value).unwrap_or("");
    text.len() == 10 && chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The sign before a title, where a newspaper says too little.
fn sign(kinds: &[&str], priced: bool) -> Option<&'static str> {
    let named = |names: &[&str]| kinds.iter().any(|kind| names.contains(kind));
    if kinds
        .iter()
        .any(|k| k.ends_with("Event") || *k == "Festival")
    {
        Some("🎫")
    } else if named(&["JobPosting"]) {
        Some("💼")
    } else if named(&["Car", "Vehicle", "Motorcycle"]) {
        Some("🚗")
    } else if named(&["Movie", "TVSeries"]) {
        Some("🎬")
    } else if named(&[
        "Apartment",
        "House",
        "SingleFamilyResidence",
        "Residence",
        "Accommodation",
        "RealEstateListing",
    ]) {
        Some("🏠")
    } else {
        priced.then_some("🏷️")
    }
}

/// The entries of a page, or `None` when it shows no list and is about
/// nothing that is sold. `page`: where the request ended. `before`: the
/// entries of the last check. A page that was read so before, or that the
/// address asks for, may have a short list, and one that has none now has an
/// empty one: the first ad for a rare thing would else count as the first
/// check.
pub fn parse(url: &str, page: &str, source: &str, before: &[Value]) -> Option<Vec<Value>> {
    let asked = Asked::of(url);
    let way = way(before);
    let base = Url::parse(page).or_else(|_| Url::parse(url)).ok()?;
    let all: Vec<Value> = ld::in_page(source).collect();
    let best = longest(&all, &base, source);
    let sure = asked.any() || way.is_some();
    let now = crate::text::now_iso();
    if !asked.list && way != Some(LIST) {
        let thing = product(&all, &base, source);
        let price = thing.and_then(|thing| price::of(thing, variant(&base).as_deref()));
        let price = price.or_else(|| match thing {
            Some(_) => None,
            // (In a list each thing has its own.)
            None => price::in_page(source).filter(|_| best.len() < LEAST),
        });
        // A shelf that says "from 99 zł" of itself is a list.
        let shelf = best.len() >= LEAST && price.as_ref().is_some_and(|price| price.from);
        if (thing.is_some() || price.is_some()) && !(shelf && way.is_none()) {
            return Some(
                about(url, &base, source, thing, price, &asked, &now)
                    .into_iter()
                    .collect(),
            );
        }
    }
    if way == Some(PRODUCT) || best.len() < LEAST && (!sure || best.is_empty()) {
        return (sure && !all.is_empty()).then(Vec::new);
    }
    let entries = best.iter().filter_map(|(link, thing)| {
        let price =
            price::of(thing, None).or_else(|| price::of(&json!({ "offers": **thing }), None));
        let amount = price.as_ref().and_then(|price| price.amount);
        // (With `prices` it is watched until it is cheap enough.)
        (asked.wants(amount) || asked.prices).then(|| {
            let mut entry = entry(link, thing, price.as_ref(), asked.prices, &now);
            entry["enclosure"] = json!(picture(thing, &base));
            asked.mark(&mut entry, amount);
            entry
        })
    });
    Some(entries.take(MAX_ITEMS).collect())
}

/// "Turntable, like new.: 100 zł" without the full stop.
fn with_price(name: &str, price: &str) -> String {
    let name = name.trim_end_matches([' ', '.', ',', ':', ';', '-']);
    format!("{name}: {price}")
}

/// Watched: an entry of its own for every price.
fn watch(entry: &mut Value, link: &str, value: &str) {
    let key = json!(format!("{link}#{value}"));
    entry["guid"] = key.clone();
    entry["identityKey"] = key;
    entry["watched"] = json!([link, value]);
}

/// The entry of a page about one thing.
fn about(
    url: &str,
    base: &Url,
    source: &str,
    thing: Option<&Value>,
    price: Option<Price>,
    asked: &Asked,
    now: &str,
) -> Option<Value> {
    let thing = thing.unwrap_or(&Value::Null);
    let link = url.split('#').next().unwrap_or(url);
    let said = |keys: &[&str]| {
        let mut said = crate::og_image::metas(source, keys).into_iter();
        said.next().map(|said| text(&json!(said)))
    };
    let name = Some(name(thing)).filter(|name| !name.is_empty());
    let name = name.or_else(|| said(&["og:title", "twitter:title"]))?;
    let version = version(thing);
    let priced = price.as_ref().filter(|price| !price.value().is_empty());
    let (title, value) = match priced {
        Some(price) => (with_price(&name, &price.shown()), price.value()),
        None if version.is_empty() => return None,
        None => (format!("{name} {version}"), version),
    };
    let about = match text(get(thing, "description")) {
        about if about.is_empty() => said(&["og:description"]).unwrap_or_default(),
        about => about,
    };
    let picture =
        picture(thing, base).or_else(|| crate::og_image::from_html(source, base.as_str()));
    let offer = first(get(thing, "offers"));
    let seller = ld::who(offer, &["seller"]).or_else(|| ld::who(thing, &["brand", "author"]));
    let kinds = ld::kinds(thing);
    let mut entry = json!({
        "title": title,
        "link": link,
        "contentSnippet": crate::parsers::snippet(&html(&about), 300),
        "isoDate": now,
        "enclosure": picture,
        "author": seller,
        "categories": if kinds.is_empty() { vec!["Product"] } else { kinds },
        "way": PRODUCT,
    });
    if let Some(price) = priced {
        entry["sign"] = json!("🏷️");
        if let Some(sale) = price::sale(price) {
            entry["offer"] = sale;
        }
        asked.mark(&mut entry, price.amount);
    }
    watch(&mut entry, link, &value);
    Some(entry)
}

fn entry(link: &str, thing: &Value, price: Option<&Price>, watched: bool, now: &str) -> Value {
    let name = name(thing);
    let shown = price.map(Price::shown).unwrap_or_default();
    let title = match shown.is_empty() {
        true => name,
        false => with_price(&name, &shown),
    };
    let mut body = String::new();
    let about = text(get(thing, "description"));
    if !about.is_empty() {
        body.push_str(&format!("<p>{}</p>", html(&about)));
    }
    let mut line = |what: &str, said: &str| {
        if !said.is_empty() {
            body.push_str(&format!("<p>**{what}:** {}</p>", html(said)));
        }
    };
    line(pick("Where", "Gdzie"), &place(thing));
    let offer = first(get(thing, "offers"));
    let state = js::or(&[get(thing, "itemCondition"), get(offer, "itemCondition")]);
    let state = match ld::word(state) {
        "NewCondition" => pick("new", "nowy"),
        "UsedCondition" => pick("used", "używany"),
        "RefurbishedCondition" => pick("refurbished", "odnowiony"),
        "DamagedCondition" => pick("damaged", "uszkodzony"),
        _ => "",
    };
    line(pick("Condition", "Stan"), state);
    let date = ["datePublished", "datePosted", "uploadDate"]
        .iter()
        .find_map(|key| time(get(thing, key)));
    let mut kinds = ld::kinds(thing);
    kinds.retain(|kind| *kind != "ListItem");
    let mut entry = json!({
        "title": title,
        "link": link,
        "contentSnippet": crate::parsers::snippet(&body, 500),
        "isoDate": date.unwrap_or_else(|| now.to_string()),
        "author": ld::who(thing, &["author", "seller", "hiringOrganization", "organizer"]),
        "guid": link,
        "categories": kinds,
        "way": LIST,
    });
    let body = crate::parsers::rich(&body);
    if !body.is_empty() {
        entry["contentText"] = json!(body);
    }
    if let Some(sign) = sign(&kinds, !shown.is_empty()) {
        entry["sign"] = json!(sign);
    }
    if watched {
        watch(
            &mut entry,
            link,
            &price.map(Price::value).unwrap_or_default(),
        );
    }
    let (starts, until) = (time(get(thing, "startDate")), time(get(thing, "endDate")));
    if starts.is_some() {
        // (The day alone of an end is no end of that evening.)
        let until = until.filter(|until| Some(until) > starts.as_ref());
        let day = is_day(get(thing, "startDate"));
        entry["offer"] = json!({ "status": "When", "starts": starts, "until": until, "day": day,
            "when": local_time(get(thing, "startDate")) });
    } else if let Some(sale) = price.and_then(price::sale) {
        entry["offer"] = sale;
    }
    entry
}

/// Ads that come in below the last one that was there before are not new:
/// others were sold, and these moved up from the next page.
pub fn slipped(before: &[Value], items: &mut [Value]) {
    if items.len() < PAGE || way(before) != Some(LIST) || way(items) != Some(LIST) {
        return;
    }
    let known: HashSet<&str> = before.iter().filter_map(|e| e["link"].as_str()).collect();
    let is_known = |item: &Value| {
        item["link"]
            .as_str()
            .is_some_and(|link| known.contains(link))
    };
    let Some(last) = items.iter().rposition(is_known) else {
        return;
    };
    for item in &mut items[last + 1..] {
        // (Of events the next ones come up.)
        if item["offer"]["status"] != "When" {
            item["oldEntry"] = json!(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(data: &[Value]) -> String {
        let scripts = data
            .iter()
            .map(|data| format!("<script type=\"application/ld+json\">{data}</script>"));
        format!("<html><head>{}</head></html>", scripts.collect::<String>())
    }

    fn read(url: &str, data: &[Value], before: &[Value]) -> Option<Vec<Value>> {
        parse(url, url, &page(data), before)
    }

    fn titles(entries: &[Value]) -> Vec<&str> {
        let titles = entries.iter().map(|entry| entry["title"].as_str().unwrap());
        titles.collect()
    }

    fn ad(number: usize, price: u32) -> Value {
        json!({ "@type": "Offer", "name": format!("Ad {number}"), "url": format!("/ad/{number}"),
            "price": price, "priceCurrency": "PLN", "areaServed": { "name": "Kraków" },
            "itemCondition": "https://schema.org/UsedCondition" })
    }

    #[test]
    fn words_after_the_address() {
        let asked = Asked::of("https://a.example/x?b=1#max=1%20500,00 zł,min=200, prices");
        assert_eq!((asked.max, asked.min), (Some(1500.0), Some(200.0)));
        assert_eq!(asked.step, None);
        assert_eq!(Asked::of("https://a.example/x#step=5%").step, Some(5.0));
        assert!(asked.prices && !asked.list && asked.any());
        assert!(asked.wants(Some(1500.0)) && !asked.wants(Some(199.9)) && !asked.wants(None));
        for plain in [
            "https://a.example/",
            "https://a.example/#top",
            "https://a.example/#pricing",
        ] {
            assert!(!super::asked(plain), "{plain}");
        }
        assert!(super::asked("https://a.example/#list"));
    }

    #[test]
    fn ads_of_a_page() {
        // olx.pl: the ads are the offers of a product named like the search.
        let url = "https://www.olx.pl/q-deck/";
        let data = [
            json!({ "@type": "BreadcrumbList", "itemListElement": [ad(7, 1), ad(8, 1), ad(9, 1), ad(10, 1)] }),
            json!({ "@type": "Product", "name": "deck", "url": url, "offers": { "@type": "AggregateOffer",
                "lowPrice": 100, "highPrice": 2000, "priceCurrency": "PLN",
                "offers": [ad(1, 1490), ad(2, 2000), ad(1, 1490), ad(3, 100)] } }),
        ];
        let read = read(url, &data, &[]).unwrap();
        assert_eq!(
            titles(&read),
            ["Ad 1: 1,490 zł", "Ad 2: 2,000 zł", "Ad 3: 100 zł"]
        );
        assert_eq!(read[0]["link"], "https://www.olx.pl/ad/1");
        assert_eq!(read[0]["guid"], read[0]["link"]);
        assert_eq!(
            read[0]["contentText"],
            "**Where:** Kraków\n**Condition:** used"
        );
        assert_eq!(
            (read[0]["sign"].as_str(), read[0]["way"].as_str()),
            (Some("🏷️"), Some("page"))
        );
        assert!(are_read(&read) && !are_read(&[json!({ "title": "x" })]));
        // What costs too much is left out, or watched until it does not.
        let cheap = super::tests::read(&format!("{url}#max=1500,min=200"), &data, &[]).unwrap();
        assert_eq!(titles(&cheap), ["Ad 1: 1,490 zł"]);
        let watched = super::tests::read(&format!("{url}#max=1500,prices"), &data, &[]).unwrap();
        let old: Vec<bool> = watched.iter().map(crate::moved::is_old).collect();
        assert_eq!(old, [false, true, false]);
        assert_eq!(
            watched[0]["watched"],
            json!(["https://www.olx.pl/ad/1", "1490 PLN"])
        );
        assert_eq!(
            watched[0]["identityKey"],
            "https://www.olx.pl/ad/1#1490 PLN"
        );
    }

    #[test]
    fn lists_in_other_forms() {
        let url = "https://shop.example/shelf/";
        let thing = |number: usize| {
            json!({ "@type": "Product", "name": format!("Thing &amp; {number}"), "url": format!("https://shop.example/t/{number}"),
                "image": ["/i.png"], "offers": { "price": number, "priceCurrency": "EUR" } })
        };
        let named = ["Thing & 1: 1 €", "Thing & 2: 2 €", "Thing & 3: 3 €"];
        let element = |n: usize| json!({ "@type": "ListItem", "position": n, "item": thing(n) });
        let list =
            json!({ "@type": "ItemList", "itemListElement": [element(1), element(2), element(3)] });
        for data in [
            vec![json!({ "@type": "CollectionPage", "mainEntity": list })],
            vec![
                json!({ "@graph": [{ "@type": "Organization", "name": "Shop", "url": "/" }, thing(1),
                { "@type": "WebPage", "name": "Shelf", "url": url }, thing(2), thing(3)] }),
            ],
            vec![thing(1), thing(2), thing(3)],
        ] {
            let read = read(url, &data, &[]).unwrap();
            assert_eq!(titles(&read), named);
            assert_eq!(read[0]["enclosure"], "https://shop.example/i.png");
        }
        // Addresses alone, with a name next to them; and too few of them.
        let bare = |n: usize| json!({ "@type": "ListItem", "name": format!("N{n}"), "item": format!("/n/{n}") });
        let read_bare = |count| {
            let all: Vec<Value> = (1..=count).map(bare).collect();
            read(
                url,
                &[json!({ "@type": "ItemList", "itemListElement": all })],
                &[],
            )
        };
        assert_eq!(titles(&read_bare(3).unwrap()), ["N1", "N2", "N3"]);
        assert_eq!(read_bare(3).unwrap()[0]["categories"], json!([]));
        assert_eq!(read_bare(2), None);
        // Nothing of all this is a list.
        let of = |kind: &str, name: &str, address: &str| -> Vec<Value> {
            let one = |n: usize| json!({ "@type": kind, "name": format!("{name}{n}"), "url": format!("{address}{n}") });
            (1..=4).map(one).collect()
        };
        for data in [
            json!({ "@type": "FAQPage", "mainEntity": of("Question", "Why", "/q") }),
            json!({ "@type": "Article", "headline": "A", "url": url, "author": of("Person", "P", "/p") }),
            json!(
                of("Product", "same", "/one?")
                    .iter()
                    .map(|_| json!({ "@type": "Product", "name": "same", "url": "/one" }))
                    .collect::<Vec<_>>()
            ),
        ] {
            assert_eq!(read(url, std::slice::from_ref(&data), &[]), None, "{data}");
        }
        assert_eq!(parse(url, url, "<html>no data</html>", &[]), None);
    }

    #[test]
    fn events_have_a_day() {
        let event = |n: usize, starts: &str, ends: &str| {
            json!({ "@type": "MusicEvent", "name": format!("Concert {n}"), "url": format!("/e/{n}"), "startDate": starts, "endDate": ends,
                "location": { "@type": "Place", "name": "Stary Maneż", "address": { "addressLocality": "Gdańsk" } } })
        };
        let data = json!([
            event(1, "2027-01-12T18:00:00+01:00", "2027-01-12T21:00:00+01:00"),
            event(2, "2027-01-15", "2027-01-15"),
            event(3, "2027", "")
        ]);
        let read = read("https://tickets.example/gdansk", &[data], &[]).unwrap();
        assert_eq!(read[0]["sign"], "🎫");
        assert_eq!(read[0]["contentText"], "**Where:** Stary Maneż, Gdańsk");
        assert_eq!(
            read[0]["offer"],
            json!({ "status": "When", "starts": "2027-01-12T17:00:00.000Z", "until": "2027-01-12T20:00:00.000Z", "day": false, "when": null })
        );
        assert_eq!(
            read[1]["offer"],
            json!({ "status": "When", "starts": "2027-01-15T12:00:00.000Z", "until": null, "day": true, "when": null })
        );
        assert!(read[2]["offer"].is_null());
        // A script for each, and an hour of which nobody says the zone.
        let alone = |n: usize| json!([event(n, "2027-10-30T20:00:00", "2027-10-30")]);
        let read = crate::words::in_polish(|| {
            super::tests::read(
                "https://tickets.example/",
                &[alone(1), alone(2), alone(3)],
                &[],
            )
        });
        let offer = &read.unwrap()[2]["offer"];
        assert_eq!(offer["when"], "30 października 2027, 20:00");
    }

    #[test]
    fn a_list_of_addresses_alone() {
        let url = "https://jobs.example/town";
        let bare = |n: usize| json!({ "@type": "ListItem", "position": n, "url": format!("https://jobs.example/ad/{n}") });
        let list = json!({ "@type": "ItemList", "itemListElement": (1..=4).map(bare).collect::<Vec<_>>() });
        let source = page(std::slice::from_ref(&list)).replace(
            "</html>",
            r#"<a href="/ad/1"><img alt="Logo of a company" src="x"></a><h2><a href="/ad/1"> Baker &amp;
                cook </a></h2><a href="/ad/2"><h3>Driver</h3><p>Kraków, 30 zł an hour, from Monday to Friday</p></a>
               <a href="/ad/3" title="Clerk"></a><a href="/ad/5">Somebody else</a></html>"#,
        );
        let read = parse(url, url, &source, &[]).unwrap();
        // (Nobody says what the fourth is.)
        assert_eq!(titles(&read), ["Baker & cook", "Driver", "Clerk"]);
        assert_eq!(read[1]["link"], "https://jobs.example/ad/2");
        assert_eq!(super::tests::read(url, &[list], &[]), None);
    }

    /// twitch.tv: the last videos of a channel, next to whose they are.
    #[test]
    fn videos_of_a_channel() {
        let video = |n: usize| {
            json!({ "@type": "VideoObject", "name": format!("Show {n}"), "url": format!("https://www.twitch.tv/videos/{n}"),
                "description": "Watch it.", "uploadDate": "2026-12-20T23:31:45Z",
                "thumbnailUrl": [format!("https://i.example/{n}-80x45.jpg"), format!("https://i.example/{n}-640x360.jpg")] })
        };
        let data = json!({ "@graph": [
            { "@type": "ProfilePage", "name": "Somebody", "mainEntity": { "@type": "Person", "name": "Somebody" } },
            { "@type": "BreadcrumbList", "itemListElement": [{ "@type": "ListItem", "name": "Home", "item": "https://www.twitch.tv" }] },
            { "@type": "ItemList", "itemListElement": [video(3), video(2), video(1)] }] });
        let read = read("https://www.twitch.tv/somebody", &[data], &[]).unwrap();
        assert_eq!(titles(&read), ["Show 3", "Show 2", "Show 1"]);
        assert_eq!(read[0]["enclosure"], "https://i.example/3-640x360.jpg");
        assert_eq!(read[0]["isoDate"], "2026-12-20T23:31:45.000Z");
    }

    #[test]
    fn a_page_of_one_product() {
        let url = "https://www.morele.net/dysk-1284/";
        let disk = |offers: Value| {
            json!({ "@type": "Product", "name": "Dysk SSD", "url": url, "image": "https://i.example/1.jpg",
                "description": "Szybki.", "offers": offers, "isRelatedTo": [ad(1, 5), ad(2, 5), ad(3, 5), ad(4, 5)] })
        };
        let price = json!({ "price": 1743, "priceCurrency": "PLN", "seller": { "@type": "Organization", "name": "Morele" } });
        // Next to a group without a price and variants without a name.
        let data = json!([{ "@type": "ProductGroup", "name": "Dysk", "url": "https://www.morele.net/#group" }, disk(price.clone()),
            { "@type": "Product", "url": "https://www.morele.net/dysk-2/" }]);
        let read_at = |url: &str, before: &[Value]| read(url, std::slice::from_ref(&data), before);
        let one = read_at(url, &[]).unwrap();
        assert_eq!(titles(&one), ["Dysk SSD: 1,743 zł"]);
        assert_eq!(
            (one[0]["author"].as_str(), one[0]["way"].as_str()),
            (Some("Morele"), Some("product"))
        );
        assert_eq!(one[0]["watched"], json!([url, "1743 PLN"]));
        assert!(!crate::moved::is_old(&one[0]));
        // Too dear for now; and what stands after # is no part of the link.
        let dear = read_at(&format!("{url}#max=1500"), &[]).unwrap();
        assert!(crate::moved::is_old(&dear[0]));
        assert_eq!(dear[0]["link"], url);
        // The page says nothing of it today, or nothing at all.
        let faq = json!({ "@type": "FAQPage" });
        assert_eq!(read(url, std::slice::from_ref(&faq), &one), Some(vec![]));
        assert_eq!(read(url, &[faq], &[]), None);
        assert_eq!(read(url, &[], &one), None);
        // A shelf that says what it costs from, and a comparison of shops.
        let from = json!({ "@type": "AggregateOffer", "lowPrice": 5, "highPrice": 50, "priceCurrency": "PLN" });
        let shelf = [disk(from.clone()), json!([ad(1, 5), ad(2, 6), ad(3, 7)])];
        assert_eq!(read(url, &shelf, &[]).unwrap().len(), 3);
        assert_eq!(
            titles(&read(url, &[disk(from)], &[]).unwrap()),
            ["Dysk SSD: from 5 zł"]
        );
        assert_eq!(
            read(&format!("{url}#list"), &[disk(price)], &[]),
            Some(vec![])
        );
        // The address of the page in capitals, and one that it calls its own.
        let shop = "https://www.morele.net/DYSK-1284";
        assert_eq!(read_at(shop, &[]).unwrap().len(), 1);
        let other = "https://www.morele.net/old-name-1284";
        assert_eq!(read_at(other, &[]), None);
        let named = page(std::slice::from_ref(&data))
            .replace("</head>", "<link href='/dysk-1284/' rel=canonical></head>");
        assert_eq!(parse(other, other, &named, &[]).unwrap().len(), 1);
        // A program: its version.
        let program = json!({ "@type": "SoftwareApplication", "name": "Tool", "softwareVersion": "2.4.1", "offers": { "price": 0 } });
        let program = read("https://tool.example/", &[program], &[]).unwrap();
        assert_eq!(titles(&program), ["Tool 2.4.1"]);
        assert_eq!(program[0]["watched"][1], "2.4.1");
    }

    #[test]
    fn ads_from_the_next_page_are_not_new() {
        let entries = |numbers: std::ops::Range<usize>, more: &[usize]| {
            let ads = more.iter().copied().chain(numbers).map(|n| ad(n, 100));
            read(
                "https://ads.example/",
                &[json!(ads.collect::<Vec<_>>())],
                &[],
            )
            .unwrap()
        };
        let old = |entries: &[Value]| -> Vec<String> {
            let old = entries.iter().filter(|entry| crate::moved::is_old(entry));
            old.map(|entry| entry["title"].as_str().unwrap().replace(": 100 zł", ""))
                .collect()
        };
        let before = entries(1..21, &[]);
        // One is new on top, two were sold, and 21 and 22 moved up.
        let mut now = entries(3..23, &[100]);
        slipped(&before, &mut now);
        assert_eq!(old(&now), ["Ad 21", "Ad 22"]);
        // All others than before, or a short list: nobody knows.
        let mut others = entries(50..70, &[]);
        slipped(&before, &mut others);
        let mut short = entries(18..24, &[]);
        slipped(&before, &mut short);
        assert!(old(&others).is_empty() && old(&short).is_empty());
    }
}
