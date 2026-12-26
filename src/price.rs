//! What something costs, as a page says it for search engines (`ld.rs`), and
//! how it changed since the last look (`json_list::since`).
//!
//! A price is kept as `1743 PLN`, with a state behind it when the thing
//! cannot be had (`1743 PLN SoldOut`, `SoldOut` alone): compared as it is,
//! and shown in the language of the posts.

use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::ld::{text, word};
use crate::words::pick;

/// Stands for the money of a page that does not name it.
const NO_MONEY: &str = "?";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Price {
    pub amount: Option<f64>,
    pub money: String,
    /// The price struck through next to it.
    pub normal: Option<f64>,
    /// The lowest of several (`AggregateOffer`).
    pub from: bool,
    /// "SoldOut", "PreOrder", "BackOrder", or nothing: it can be had.
    pub state: &'static str,
}

/// "1743", "1 279,00", "1,279.00 zł", "1.279,00". Three digits after the only
/// mark are thousands, unless nothing but a zero stands before it.
pub fn number(value: &Value) -> Option<f64> {
    let said = match value {
        Value::Number(number) => return number.as_f64(),
        value => value.as_str()?,
    };
    let digits: String = said
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '.' | ','))
        .collect();
    let digits = digits.trim_matches(['.', ',']);
    let last = digits.rfind(['.', ',']);
    let cents = last.filter(|&at| {
        let (before, after) = (&digits[..at], &digits[at + 1..]);
        let mark = &digits[at..=at];
        let other = before.contains(['.', ',']);
        match before.contains(mark) {
            true => false,
            false => other || after.len() != 3 || before == "0",
        }
    });
    let plain = |part: &str| part.replace(['.', ','], "");
    match cents {
        Some(at) => format!("{}.{}", plain(&digits[..at]), &digits[at + 1..]),
        None => plain(digits),
    }
    .parse()
    .ok()
}

fn state(offer: &Value) -> &'static str {
    match word(get(offer, "availability")) {
        "OutOfStock" | "SoldOut" | "Discontinued" => "SoldOut",
        "PreOrder" | "PreSale" => "PreOrder",
        "BackOrder" | "MadeToOrder" => "BackOrder",
        _ => "",
    }
}

/// The price of one offer. Prices for members of a club and those of a litre
/// or a kilogram are others.
fn of_offer(offer: &Value) -> Option<Price> {
    let more = get(offer, "priceSpecification");
    let more: Vec<&Value> = match more {
        Value::Array(list) => list.iter().collect(),
        one => vec![one],
    };
    let struck = |spec: &Value| {
        let kind = word(get(spec, "priceType"));
        [
            "StrikethroughPrice",
            "ListPrice",
            "MSRP",
            "SRP",
            "RegularPrice",
        ]
        .contains(&kind)
    };
    let common = |spec: &&&Value| {
        ["validForMemberTier", "referenceQuantity"]
            .iter()
            .all(|key| get(spec, key).is_null())
    };
    let cost = |part: &Value| {
        let price = ["price", "lowPrice"].map(|key| number(get(part, key)));
        price.into_iter().flatten().find(|amount| *amount > 0.0)
    };
    let own = cost(offer).map(|amount| (amount, offer));
    let (amount, place) = own
        .or_else(|| {
            let mut specs = more.iter().filter(common).filter(|spec| !struck(spec));
            specs.find_map(|spec| Some((cost(spec)?, *spec)))
        })
        .map_or((None, offer), |(amount, place)| (Some(amount), place));
    let normal = more.iter().filter(common).filter(|spec| struck(spec));
    let normal = normal.filter_map(|spec| cost(spec)).next();
    let money = [place, offer]
        .iter()
        .map(|part| text(get(part, "priceCurrency")))
        .find(|money| !money.is_empty());
    let state = state(offer);
    (amount.is_some() || !state.is_empty()).then(|| Price {
        amount,
        money: money.unwrap_or_default(),
        normal: normal.filter(|normal| amount.is_some_and(|amount| *normal > amount)),
        from: crate::ld::is(offer, &["AggregateOffer"])
            && number(get(offer, "highPrice")) != amount,
        state,
    })
}

/// What a thing costs: the lowest price of the offers that can be had.
/// `variant`: the one that the page's address names (`?variant=123`).
pub fn of(thing: &Value, variant: Option<&str>) -> Option<Price> {
    fn offers<'a>(thing: &'a Value, all: &mut Vec<&'a Value>) {
        let list = |value: &'a Value| match value {
            Value::Array(list) => list.iter().collect(),
            Value::Object(_) => vec![value],
            _ => Vec::new(),
        };
        for offer in list(get(thing, "offers")) {
            let inner = list(get(offer, "offers"));
            match inner.iter().any(|offer| of_offer(offer).is_some()) {
                true => all.extend(inner),
                false => all.push(offer),
            }
        }
        // (`ProductGroup`)
        for kind in list(get(thing, "hasVariant")) {
            offers(kind, all);
        }
    }
    let mut all = Vec::new();
    offers(thing, &mut all);
    if let Some(variant) = variant {
        let named = |offer: &&&Value| {
            let address = js::trimmed_str(get(offer, "url")).unwrap_or("");
            address.ends_with(&format!("variant={variant}"))
        };
        if let Some(offer) = all.iter().find(named) {
            return of_offer(offer);
        }
    }
    let prices: Vec<Price> = all.iter().filter_map(|offer| of_offer(offer)).collect();
    let several = prices.iter().any(|price| price.amount != prices[0].amount);
    let cheapest = |sold_out: bool| {
        prices
            .iter()
            .filter(|price| sold_out || price.state != "SoldOut")
            .min_by(|a, b| {
                let cost = |price: &Price| price.amount.unwrap_or(f64::MAX);
                cost(a).total_cmp(&cost(b))
            })
    };
    let mut price = cheapest(false).or_else(|| cheapest(true))?.clone();
    price.from |= several;
    Some(price)
}

/// The price of a page that says it in its `<meta>` tags or next to the
/// price itself (`itemprop`), as many shops do.
pub fn in_page(html: &str) -> Option<Price> {
    let meta = |keys: &[&str]| crate::og_image::metas(html, keys).into_iter().next();
    let marked = |name: &str| marked(html, name);
    let amount = meta(&[
        "product:sale_price:amount",
        "product:price:amount",
        "og:price:amount",
    ])
    .or_else(|| marked("price"))?;
    let money =
        meta(&["product:price:currency", "og:price:currency"]).or_else(|| marked("priceCurrency"));
    let there = meta(&["product:availability", "og:availability"])
        .or_else(|| marked("availability"))
        .unwrap_or_default()
        .to_lowercase()
        .replace([' ', '_', '-'], "");
    let there = there.rsplit('/').next().unwrap_or("").to_string();
    Some(Price {
        amount: number(&json!(amount)).filter(|amount| *amount > 0.0),
        money: money.unwrap_or_default(),
        state: match there.as_str() {
            "outofstock" | "oos" | "soldout" | "discontinued" => "SoldOut",
            "preorder" | "presale" => "PreOrder",
            "backorder" | "availablefororder" | "madetoorder" => "BackOrder",
            _ => "",
        },
        ..Default::default()
    })
    .filter(|price| price.amount.is_some())
}

/// The content of the one element with this `itemprop`. In a list every
/// thing has one.
fn marked(html: &str, name: &str) -> Option<String> {
    let mut found: Option<String> = None;
    for quote in ['"', '\''] {
        let mark = format!("itemprop={quote}{name}{quote}");
        for (at, _) in html.match_indices(&mark) {
            let start = html[..at].rfind('<')?;
            let tag = &html[start..html[at..].find('>')? + at];
            let value = ["content=", "href="].iter().find_map(|key| {
                let value = &tag[tag.find(key)? + key.len()..];
                let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
                value[1..].split(quote).next().map(str::to_string)
            })?;
            if found.as_ref().is_some_and(|found| *found != value) {
                return None;
            }
            found = Some(value);
        }
    }
    found.filter(|value| !value.trim().is_empty())
}

fn cost(amount: f64, money: &str) -> String {
    let cents = (amount.abs().min(1e15) * 100.0).round() as i64;
    let whole = crate::words::thousands(cents / 100);
    let amount = match cents % 100 {
        0 => whole,
        cents => format!("{whole}{}{cents:02}", pick(".", ",")),
    };
    let money = match money {
        "PLN" => "zł",
        "EUR" => "€",
        "GBP" => "£",
        "USD" => "$",
        "CZK" => "Kč",
        NO_MONEY => "",
        other => other,
    };
    format!("{amount} {money}").trim_end().to_string()
}

fn state_words(state: &str) -> &'static str {
    match state {
        "SoldOut" => pick("not available", "niedostępne"),
        "PreOrder" => pick("pre-order", "przedsprzedaż"),
        "BackOrder" => pick("on order", "na zamówienie"),
        _ => "",
    }
}

impl Price {
    /// "1743 PLN SoldOut"
    pub fn value(&self) -> String {
        let amount = self.amount.map(|amount| {
            let money = Some(self.money.as_str()).filter(|money| is_money(money));
            format!("{amount} {}", money.unwrap_or(NO_MONEY))
        });
        let parts = [amount.as_deref().unwrap_or(""), self.state];
        parts.join(" ").trim().to_string()
    }

    /// "1 743 zł", "from 1 743 zł, not available"
    pub fn shown(&self) -> String {
        let amount = self.amount.map(|amount| {
            let from = if self.from { pick("from ", "od ") } else { "" };
            format!("{from}{}", cost(amount, &self.money))
        });
        let parts = [amount.as_deref().unwrap_or(""), state_words(self.state)];
        let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        parts.join(", ")
    }

    fn read(value: &str) -> Option<Price> {
        let state = |word: &str| {
            let states = ["SoldOut", "PreOrder", "BackOrder"];
            states.into_iter().find(|state| *state == word)
        };
        let parts: Vec<&str> = value.split(' ').collect();
        let (amount, money, state) = match parts[..] {
            [word] => (None, "", state(word)?),
            [amount, money] => (Some(amount), money, ""),
            [amount, money, word] => (Some(amount), money, state(word)?),
            _ => return None,
        };
        if amount.is_some() && !is_money(money) && money != NO_MONEY {
            return None;
        }
        Some(Price {
            amount: amount.map(str::parse).transpose().ok()?,
            money: money.to_string(),
            state,
            ..Default::default()
        })
    }
}

/// "PLN"
fn is_money(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())
}

/// How many percent less than `normal`; 100 only of what is free ("−100%" stood
/// under something for a cent instead of 20 €), and none of what was free.
pub fn percent_off(amount: f64, normal: f64) -> f64 {
    if normal <= 0.0 {
        return 0.0;
    }
    let off = ((normal - amount) / normal * 100.0).round();
    if amount > 0.0 { off.min(99.0) } else { off }
}

/// What a watched thing costs now, and how many percent less than it did
/// (`was`); less than nothing when it got dearer. `None`: no price is watched.
pub fn watched(entry: &Value) -> Option<(Option<f64>, Option<f64>)> {
    let read = |value: &Value| Price::read(js::trimmed_str(value)?);
    let price = read(get(entry, "watched").get(1)?)?;
    let was = read(get(entry, "was")).filter(|was| was.money == price.money);
    let off = price.amount.zip(was.and_then(|was| was.amount));
    let off = off.map(|(now, was)| percent_off(now, was));
    Some((price.amount, off))
}

/// The normal price of something on sale, as the line of a post
/// (`deliver::offer_line`).
pub fn sale(price: &Price) -> Option<Value> {
    let (amount, normal) = (price.amount?, price.normal?);
    let off = percent_off(amount, normal);
    (off >= 1.0 && price.state != "SoldOut")
        .then(|| json!({ "status": format!("Sale −{off}%"), "price": cost(normal, &price.money) }))
}

/// How many prices of the last day are kept of one that never rests.
const SAID: usize = 20;

/// What readers know of a price, and whether they are told the one of now.
pub struct Told {
    /// `[value, time]` of the last day, and of the last one always.
    pub said: Vec<[String; 2]>,
    /// The price that they were told last.
    pub known: String,
    /// Since when it is another one that they were not told.
    pub held: Option<String>,
    pub news: bool,
}

/// What readers are not told of: a change of less than one part in a hundred
/// (keys change by cents all day), unless the address asks for another step
/// (`#step=5`), kept in [`STEP`].
const SMALL: f64 = 0.01;
/// The field of an entry with the step that its address asks for.
pub const STEP: &str = "step";
/// The field of an entry that is dearer or cheaper than its address wants.
pub const BEYOND: &str = "beyond";

/// Whether the price of `item` is as good as the one that readers know.
/// Within the limit (`#max=`) for the first time it never is.
fn is_small(last: &Value, item: &Value, known: &Price, price: &Price) -> bool {
    let beyond = |entry: &Value| get(entry, BEYOND) == &json!(true);
    let (Some(known_amount), Some(amount)) = (known.amount, price.amount) else {
        return false;
    };
    let step = get(item, STEP).as_f64().unwrap_or(SMALL);
    known.money == price.money
        && known.state == price.state
        && (!beyond(last) || beyond(item))
        && (amount - known_amount).abs() < step * known_amount
}

/// The servers of some shops do not agree (allkeyshop: €12.39, €12.77, €12.39,
/// €12.77 within two hours), and others try prices. A price that was said
/// within the last day waits until it is there for six hours; "sold out" and
/// "available again" are said twice a day, and then wait for one. `None`: what
/// is watched is no price.
pub fn told(last: &Value, item: &Value, had: &str, value: &str, now: &str) -> Option<Told> {
    let price = Price::read(value)?;
    let said = last["told"].as_array().into_iter().flatten();
    let mut said: Vec<[String; 2]> = said.map(|one| [text(&one[0]), text(&one[1])]).collect();
    let known = said.last().map_or(had, |one| one[0].as_str()).to_string();
    if value == known {
        let (held, news) = (None, false);
        return Some(Told {
            said,
            known,
            held,
            news,
        });
    }
    if Price::read(&known).is_some_and(|known| is_small(last, item, &known, &price)) {
        // (Small steps add up: they are counted from the price that was told.)
        if said.is_empty() {
            said.push([known.clone(), now.to_string()]);
        }
        let (held, news) = (None, false);
        return Some(Told {
            said,
            known,
            held,
            news,
        });
    }
    let time = |at: &str| crate::text::parse_date_str(at).map(|at| at.timestamp());
    let lasts = |at: &str| Some(time(now)? - time(at)?);
    let within = |at: &str, hours: i64| lasts(at).is_some_and(|seconds| seconds < hours * 3600);
    let gone = |value: &str| value.ends_with("SoldOut");
    let (times, most, hours) = if gone(&known) == gone(value) {
        let same = said
            .iter()
            .filter(|[one, at]| one == value && within(at, 24));
        (same.count(), 1, 6)
    } else {
        // (Before the first of them it was there, as things mostly are.)
        let before = std::iter::once(false).chain(said.iter().map(|[one, _]| gone(one)));
        let turns = before.zip(&said).filter(|(before, [one, at])| {
            gone(one) == gone(value) && gone(one) != *before && within(at, 24)
        });
        (turns.count(), 2, 1)
    };
    let held = js::trimmed_str(get(last, "held")).filter(|_| value == had);
    let held = held.unwrap_or(now).to_string();
    let news = times < most || !within(&held, hours);
    if news {
        said.retain(|[_, at]| within(at, 24));
        said.drain(..said.len().saturating_sub(SAID));
        said.push([value.to_string(), now.to_string()]);
    }
    let held = (!news).then_some(held);
    Some(Told {
        said,
        known,
        held,
        news,
    })
}

/// How the price of `item` changed since `last`, the entry of the check
/// before: `was`, what it was, and the lowest one since the first look, which
/// goes on from one check to the next. `None`: it did not, or what is watched
/// is no price.
pub fn changed(last: &Value, item: &mut Value, now: &str) -> Option<String> {
    let price = Price::read(js::trimmed_str(get(item, "watched").get(1)?)?)?;
    let today = now.get(..10)?;
    let since = js::trimmed_str(get(last, "since"))
        .unwrap_or(today)
        .to_string();
    // [value, day]
    let had = js::trimmed_str(path(last, &["low"]).get(0).unwrap_or(&Value::Null));
    let had = had
        .and_then(Price::read)
        .filter(|low| low.money == price.money);
    let had = had.and_then(|low| Some((low.amount?, text(&last["low"][1]))));
    let cost = price.amount.filter(|_| price.state != "SoldOut");
    if had
        .as_ref()
        .is_none_or(|(low, _)| cost.is_some_and(|cost| cost < *low))
        && cost.is_some()
    {
        let value = Price {
            state: "",
            ..price.clone()
        }
        .value();
        item["low"] = json!([value, today]);
    } else if had.is_some() {
        item["low"] = last["low"].clone();
    }
    item["since"] = json!(since);
    let was = Price::read(js::trimmed_str(get(item, "was"))?)?;
    let both = was
        .amount
        .zip(price.amount)
        .filter(|_| was.money == price.money);
    let change = |sign: &str, category: &str| (sign.to_string(), category.to_string());
    let (sign, category) = match both {
        _ if price.state == "SoldOut" && was.state != "SoldOut" => change("🚫", "Sold out"),
        _ if price.state != "SoldOut" && was.state == "SoldOut" => change("✅", "Available again"),
        Some((was, now)) if now < was => change("📉", "Price drop"),
        Some((was, now)) if now > was => change("📈", "Price rise"),
        _ => change("🏷️", "Price"),
    };
    item["sign"] = json!(sign);
    if let Some(categories) = item["categories"].as_array_mut() {
        categories.push(json!(category));
    }
    let mut lines = Vec::new();
    match category.as_str() {
        "Sold out" => lines.push(pick("Sold out", "Wyprzedane").to_string()),
        "Available again" => lines.push(pick("Available again", "Znów dostępne").to_string()),
        _ => {}
    }
    if was.amount != price.amount || was.money != price.money {
        let percent = both.map_or(0, |(was, now)| -percent_off(now, was) as i64);
        let percent = match percent {
            0 => String::new(),
            up @ 1.. => format!(" (+{up}%)"),
            down => format!(" (−{}%)", -down),
        };
        let was = Price { state: "", ..was }.shown();
        if !was.is_empty() {
            lines.push(format!("**{}:** {was}{percent}", pick("Before", "Było")));
        }
    }
    // (On the first day there is nothing to look back on.)
    if since != today
        && let (Some(cost), Some((low, at))) = (cost, had)
    {
        let since = day(&since);
        if cost <= low
            && let Some(categories) = item["categories"].as_array_mut()
        {
            categories.push(json!("Lowest price"));
        }
        lines.push(match cost <= low {
            true => format!(
                "{} {since}",
                pick("The lowest price since", "Najniższa cena od")
            ),
            false => {
                let low = Price {
                    amount: Some(low),
                    money: price.money,
                    ..Default::default()
                };
                let lowest = pick("Lowest since", "Najniżej od");
                format!("**{lowest} {since}:** {} ({})", low.shown(), day(&at))
            }
        });
    }
    Some(lines.join("\n"))
}

/// "2026-12-25" → "25 December 2026", "25.12.2026"
fn day(date: &str) -> String {
    let date = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d");
    date.map_or_else(
        |_| String::new(),
        |date| date.format(pick("%-d %B %Y", "%-d.%m.%Y")).to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::in_polish;

    #[test]
    fn numbers_of_all_shops() {
        for (said, amount) in [
            (json!(1743), 1743.0),
            (json!(168.35), 168.35),
            (json!("279"), 279.0),
            (json!("53.49"), 53.49),
            (json!("1,279.00"), 1279.0),
            (json!("1.279,00 zł"), 1279.0),
            (json!("1 743,5 zł"), 1743.5),
            (json!("12.999.000"), 12_999_000.0),
            (json!("1.279"), 1279.0),
            (json!("0.125"), 0.125),
            (json!("PLN 5,-"), 5.0),
        ] {
            assert_eq!(number(&said), Some(amount), "{said}");
        }
        assert_eq!(number(&json!("ask")), None);
        assert_eq!(number(&Value::Null), None);
    }

    /// The forms of the shops that were looked at on 25.12.2026.
    #[test]
    fn offers_of_all_shops() {
        let sold_out = "https://schema.org/OutOfStock";
        for (offers, value, shown) in [
            // morele.net
            (
                json!({ "@type": "Offer", "price": 1743, "priceCurrency": "PLN", "availability": "https://schema.org/InStock" }),
                "1743 PLN",
                "1 743 zł",
            ),
            // taniaksiazka.pl
            (
                json!({ "@type": "Offer", "price": "111.93", "priceCurrency": "PLN", "availability": sold_out }),
                "111.93 PLN SoldOut",
                "111,93 zł, niedostępne",
            ),
            // eneba.com: sold out, and no price of 0.
            (
                json!({ "@type": "Offer", "price": 0, "priceCurrency": "USD", "availability": "https://schema.org/SoldOut" }),
                "SoldOut",
                "niedostępne",
            ),
            // xbox.com, with the price struck through; one for members.
            (
                json!({ "@type": "Offer", "availability": "InStock", "priceSpecification": [
                    { "price": 100, "priceCurrency": "PLN", "validForMemberTier": { "@type": "MemberProgramTier" } },
                    { "priceType": "https://schema.org/StrikethroughPrice", "price": 299, "priceCurrency": "PLN" },
                    { "price": 194.35, "priceCurrency": "PLN" }] }),
                "194.35 PLN",
                "194,35 zł",
            ),
            // allkeyshop.com
            (
                json!({ "@type": "AggregateOffer", "lowPrice": 12.39, "highPrice": 79.35, "priceCurrency": "EUR" }),
                "12.39 EUR",
                "od 12,39 €",
            ),
            // Several: the cheapest of those that can be had.
            (
                json!([{ "price": 10, "priceCurrency": "USD", "availability": sold_out },
                    { "price": 30, "priceCurrency": "USD" }, { "price": 20, "priceCurrency": "USD" }]),
                "20 USD",
                "od 20 $",
            ),
            (
                json!({ "price": "19.50", "availability": "PreOrder" }),
                "19.5 ? PreOrder",
                "19,50, przedsprzedaż",
            ),
        ] {
            let price = of(&json!({ "offers": offers }), None).unwrap();
            assert_eq!(price.value(), value);
            assert_eq!(in_polish(|| price.shown()).replace('\u{a0}', " "), shown);
            let read = Price::read(value).unwrap();
            assert_eq!(read.value(), value);
        }
        for nothing in [
            json!({}),
            json!({ "offers": { "@type": "Offer", "price": "" } }),
            json!({ "offers": { "price": 5, "referenceQuantity": {} }, "name": "x" })["name"]
                .clone(),
        ] {
            assert_eq!(of(&nothing, None), None, "{nothing}");
        }
        for other in ["1.2.3", "164.0a1", "1.2 beta", "v2", ""] {
            assert!(Price::read(other).is_none(), "{other}");
        }
    }

    #[test]
    fn a_hundred_percent_off_is_free() {
        for (now, normal, off) in [
            (0.01, 20.0, 99.0),
            (0.0, 20.0, 100.0),
            (15.0, 20.0, 25.0),
            (19.99, 20.0, 0.0),
            (30.0, 20.0, -50.0),
            (5.0, 0.0, 0.0),
        ] {
            assert_eq!(percent_off(now, normal), off, "{now} of {normal}");
        }
    }

    #[test]
    fn a_variant_and_a_sale() {
        let dock = |name: &str, price: f64, variant: u32| {
            json!({ "@type": "Offer", "name": name, "price": price, "priceCurrency": "USD",
                "url": format!("https://jsaux.com/products/dock?variant={variant}") })
        };
        let shop = json!({ "offers": [dock("Dock", 29.99, 1), dock("Dock & charger", 59.99, 2)] });
        assert_eq!(of(&shop, None).unwrap().shown(), "from 29.99 $");
        assert_eq!(of(&shop, Some("2")).unwrap().shown(), "59.99 $");
        assert_eq!(of(&shop, Some("3")).unwrap().shown(), "from 29.99 $");
        let group = json!({ "@type": "ProductGroup", "hasVariant": [
            { "@type": "Product", "offers": dock("S", 5.0, 7) },
            { "@type": "Product", "offers": dock("M", 5.0, 8) }] });
        assert_eq!(of(&group, None).unwrap().shown(), "5 $");
        // gog.com
        let game = json!({ "offers": [{ "price": "17.99", "priceCurrency": "USD", "priceSpecification":
            { "priceType": "https://schema.org/StrikethroughPrice", "price": "59.99", "priceCurrency": "USD" } }] });
        let price = of(&game, None).unwrap();
        assert_eq!(
            sale(&price),
            Some(json!({ "status": "Sale −70%", "price": "59.99 $" }))
        );
        assert_eq!(sale(&of(&shop, None).unwrap()), None);
    }

    #[test]
    fn prices_in_meta_tags_and_marks() {
        let page = r#"<head><meta property="product:price:amount" content="1,279.00">
            <meta property="product:price:currency" content="SGD"><meta property="product:availability" content="out of stock"></head>"#;
        assert_eq!(in_page(page).unwrap().value(), "1279 SGD SoldOut");
        let page = r#"<head></head><div><meta itemprop="availability" content="http://schema.org/InStock" />
            <meta itemprop="priceCurrency" content="USD" /><meta itemprop="price" content="53.49" data-price-eur="49.99" /></div>"#;
        assert_eq!(in_page(page).unwrap().value(), "53.49 USD");
        // A shelf: every thing has one.
        let shelf = r#"<meta itemprop="price" content="1"><meta itemprop="price" content="2">"#;
        assert_eq!(in_page(shelf), None);
        assert_eq!(in_page("<p>itemprop=\"price\"</p>"), None);
        assert_eq!(in_page(""), None);
    }

    #[test]
    fn what_changed() {
        let look = |last: &Value, value: &str, was: Option<&str>, now: &str| {
            let mut item =
                json!({ "watched": ["a", value], "categories": ["Product"], "was": was });
            let said = in_polish(|| changed(last, &mut item, now));
            (item, said.map(|said| said.replace('\u{a0}', " ")))
        };
        let (first, said) = look(&Value::Null, "1743 PLN", None, "2026-12-25T10:00:00Z");
        assert_eq!(said, None);
        assert_eq!(first["low"], json!(["1743 PLN", "2026-12-25"]));
        let (cheap, said) = look(&first, "1599 PLN", Some("1743 PLN"), "2027-01-03T10:00:00Z");
        assert_eq!(
            said.unwrap(),
            "**Było:** 1 743 zł (−8%)\nNajniższa cena od 25.12.2026"
        );
        assert_eq!(cheap["sign"], "📉");
        let lowest = json!(["Product", "Price drop", "Lowest price"]);
        assert_eq!(cheap["categories"], lowest);
        let (dear, said) = look(&cheap, "1700 PLN", Some("1599 PLN"), "2027-01-10T10:00:00Z");
        assert_eq!(
            said.unwrap(),
            "**Było:** 1 599 zł (+6%)\n**Najniżej od 25.12.2026:** 1 599 zł (3.01.2027)"
        );
        assert_eq!(
            (dear["sign"].as_str(), &dear["low"]),
            (Some("📈"), &cheap["low"])
        );
        assert_eq!(dear["categories"], json!(["Product", "Price rise"]));
        let (gone, said) = look(
            &dear,
            "1700 PLN SoldOut",
            Some("1700 PLN"),
            "2027-01-11T10:00:00Z",
        );
        assert_eq!(said.unwrap(), "Wyprzedane");
        assert_eq!(gone["categories"][1], "Sold out");
        let (back, said) = look(
            &gone,
            "1500 PLN",
            Some("1700 PLN SoldOut"),
            "2027-02-01T10:00:00Z",
        );
        assert_eq!(
            said.unwrap(),
            "Znów dostępne\n**Było:** 1 700 zł (−12%)\nNajniższa cena od 25.12.2026"
        );
        assert_eq!(back["sign"], "✅");
        // What was free costs something, and the way back.
        let (_, said) = look(&Value::Null, "5 PLN", Some("0 PLN"), "2027-02-01T10:00:00Z");
        assert_eq!(said.unwrap(), "**Było:** 0 zł");
        let (_, said) = look(&Value::Null, "0 PLN", Some("5 PLN"), "2027-02-01T10:00:00Z");
        assert_eq!(said.unwrap(), "**Było:** 5 zł (−100%)");
        // The shop has another currency now: nothing to compare.
        let (euro, said) = look(&back, "350 EUR", Some("1500 PLN"), "2027-02-02T10:00:00Z");
        assert_eq!(said.unwrap(), "**Było:** 1 500 zł");
        assert_eq!(euro["low"], json!(["350 EUR", "2027-02-02"]));
        // A version is no price.
        let (_, said) = look(&Value::Null, "1.2.3", Some("1.2.2"), "2027-02-02T10:00:00Z");
        assert_eq!(said, None);
    }

    /// What is posted when a price goes there and back: `Some` with the one
    /// that the post says it was.
    #[test]
    fn a_price_that_goes_there_and_back() {
        let mut list: Vec<Value> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut look = |value: &str, now: &str| {
            let item =
                json!({ "watched": ["a", value], "identityKey": format!("a#{value}"), "way": "x" });
            list = crate::json_list::since(&list, vec![item], now);
            let key = text(&list[0]["identityKey"]);
            let new = seen.insert(key) && !crate::moved::is_old(&list[0]);
            new.then(|| text(&list[0]["was"]))
        };
        let (cheap, dear, none) = ("12.39 EUR", "12.77 EUR", "12.39 EUR SoldOut");
        for (value, now, said) in [
            (cheap, "2026-12-25T10:00:00Z", Some("")),
            (dear, "2026-12-25T10:30:00Z", Some(cheap)),
            (cheap, "2026-12-25T11:00:00Z", Some(dear)),
            // And again: not before it is that for six hours.
            (dear, "2026-12-25T11:30:00Z", None),
            (cheap, "2026-12-25T12:00:00Z", None),
            (dear, "2026-12-25T12:30:00Z", None),
            (dear, "2026-12-25T18:29:00Z", None),
            (dear, "2026-12-25T18:30:00Z", Some(cheap)),
            (dear, "2026-12-25T19:00:00Z", None),
            // Another one is news at once, and so is an old one after a day.
            ("11.99 EUR", "2026-12-25T19:30:00Z", Some(dear)),
            (dear, "2026-12-25T20:00:00Z", None),
            ("11.99 EUR", "2026-12-26T19:30:00Z", None),
            (dear, "2026-12-26T19:31:00Z", Some("11.99 EUR")),
            (cheap, "2026-12-27T10:00:00Z", Some(dear)),
            // Gone and back twice a day, then after an hour.
            (none, "2026-12-27T12:00:00Z", Some(cheap)),
            (cheap, "2026-12-27T12:10:00Z", Some(none)),
            (none, "2026-12-27T12:20:00Z", Some(cheap)),
            (cheap, "2026-12-27T12:30:00Z", Some(none)),
            (none, "2026-12-27T12:40:00Z", None),
            (none, "2026-12-27T13:40:00Z", Some(cheap)),
        ] {
            assert_eq!(look(value, now).as_deref(), said, "{value} {now}");
        }
    }

    #[test]
    fn a_change_that_is_none() {
        let looks = |more: Value, looks: &[(f64, Option<&str>)]| {
            let mut list: Vec<Value> = Vec::new();
            for (hour, (amount, said)) in looks.iter().enumerate() {
                let value = format!("{amount} EUR");
                let mut item = json!({ "watched": ["a", value], "identityKey": format!("a#{value}"), "way": "x" });
                item[STEP] = more[STEP].clone();
                if more["max"].as_f64().is_some_and(|max| *amount > max) {
                    (item[BEYOND], item["oldEntry"]) = (json!(true), json!(true));
                }
                let before = text(get(list.first().unwrap_or(&Value::Null), "identityKey"));
                list = crate::json_list::since(
                    &list,
                    vec![item],
                    &format!("2026-12-25T{hour:02}:00:00Z"),
                );
                let new =
                    text(&list[0]["identityKey"]) != before && !crate::moved::is_old(&list[0]);
                let new = new.then(|| text(&list[0]["was"]));
                assert_eq!(new.as_deref(), *said, "{amount} at {hour}, {more}");
            }
        };
        // Cents, also many times: from the price that was told.
        let known = Some("100 EUR");
        looks(
            json!({}),
            &[
                (100.0, Some("")),
                (99.6, None),
                (99.2, None),
                (99.6, None),
                (98.9, known),
                (99.5, None),
            ],
        );
        looks(json!({}), &[(100.0, Some("")), (101.0, known)]);
        looks(
            json!({ STEP: 0.05 }),
            &[(100.0, Some("")), (96.0, None), (95.0, known)],
        );
        looks(json!({ STEP: 0.0 }), &[(100.0, Some("")), (99.99, known)]);
        // Cheap enough now, by a cent.
        looks(
            json!({ "max": 100.0 }),
            &[(100.4, None), (100.0, Some("100.4 EUR")), (99.9, None)],
        );
    }
}
