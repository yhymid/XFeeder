//! What an entry says it costs, how much less that is than usual, and whether
//! the offer is over, for `Filters.MaxPrice`, `MinDiscount` and `SkipExpired`.
//!
//! The sources say it in their own places: a giveaway or a sale of a store in
//! its `offer`, a watched price in `watched`, the feeds of Pepper and its
//! sister sites in the first line of the text (`**149zł - MediaMarkt**`), all
//! others in the title ("… $52.30 + Free S&H", "… za 49,99 zł (70 zł taniej)",
//! "… -85%").
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::js::{self, get};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Said {
    /// In whatever money the entry has.
    pub price: Option<f64>,
    /// In percent, 100 for what is free; less than nothing for a price that
    /// went up.
    pub off: Option<f64>,
}

/// What stands behind a sum that is no price: "75 zł mniej", "£25 off",
/// "10€ offerts", "42,85€/l".
const LESS: [&str; 22] = [
    "/",
    "off",
    "taniej",
    "mniej",
    "rabat",
    "zniżk",
    "cashback",
    "zwrot",
    "voucher",
    "bon",
    "rabatt",
    "günstiger",
    "gutschein",
    "coupon",
    "-coupon",
    "sparen",
    "de réduction",
    "offert",
    "remise",
    "de remise",
    "korting",
    "gift card",
];

/// And before one: "przy zakupach za 250 zł", "Spend $40, Get $10".
const NOT: [&str; 13] = [
    "zakupach za",
    "zakupach od",
    "zakupów za",
    "wydaj",
    "tranche de",
    "spend",
    "over",
    "get",
    "save",
    "spare",
    "extra",
    "bis zu",
    "up to",
];

/// "£1,500", "52.30 $", "1 279,00 zł", "5 999zł".
static MONEY: LazyLock<Regex> = LazyLock::new(|| {
    let sum = r"\d{1,3}(?:[ .,\u{a0}\u{202f}]\d{3})+(?:[.,]\d{1,2})?|\d+(?:[.,]\d{1,2})?";
    let after = r"zł|pln|€|euro?|£|gbp|\$|usd|kč|czk|chf|kr|sek|nok|dkk";
    Regex::new(&format!(
        r"(?i)(?:[$£€]\s?({sum}))|(?:\b({sum})\s?(?:{after})(?:\b|$|[^\w]))"
    ))
    .expect("a valid expression")
});

/// "-85%", "−35%", "50% off", "80% taniej"
static PERCENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:^|[\s(\[:])[-−–]\s?(\d{1,3})\s?%|\b(\d{1,3})\s?%\s?(?:off\b|taniej|zniżk|rabat|günstiger|reduziert|de r[eé]duction|korting)",
    )
    .expect("a valid expression")
});

/// "$142 million", "$100M", "15 mln zł": news of money, not a price.
static LARGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[kmb]|bn|mln|mld|mrd|mio|tys|million|billion|trillion|milion|miliard)(?:ów|y|a|en)?\b")
        .expect("a valid expression")
});

/// The first sum of a text that is a price.
fn price_in(text: &str) -> Option<f64> {
    MONEY.captures_iter(text).find_map(|found| {
        let sum = found.get(1).or(found.get(2))?;
        let whole = found.get(0)?;
        // (The sign after the money may be the first of what follows.)
        let end = match found.get(2) {
            Some(_) => {
                let last = whole.as_str().chars().next_back()?;
                let borrowed = !(last.is_alphanumeric() || "€£$".contains(last));
                whole.end() - if borrowed { last.len_utf8() } else { 0 }
            }
            None => whole.end(),
        };
        let after = text[end..].trim_start().to_lowercase();
        let before = text[..whole.start()].trim_end().to_lowercase();
        let less = LARGE.is_match(&after)
            || LESS.iter().any(|word| after.starts_with(word))
            || NOT.iter().any(|word| before.ends_with(word));
        (!less).then(|| crate::price::number(&Value::from(sum.as_str())))?
    })
}

/// The largest discount that a title names.
fn percent_in(title: &str) -> Option<f64> {
    let found = PERCENT.captures_iter(title);
    let percents = found.filter_map(|found| {
        let percent: f64 = found.get(1).or(found.get(2))?.as_str().parse().ok()?;
        (1.0..=100.0).contains(&percent).then_some(percent)
    });
    percents.reduce(f64::max)
}

/// The price in the first line of a deal: `**149zł - MediaMarkt**`.
fn first_line(text: &str) -> Option<f64> {
    let line = text.lines().next()?.strip_prefix("**")?;
    let sum = line.split(" - ").next()?;
    let sum = sum.trim_end_matches('*').trim();
    let only = MONEY.find(sum)?;
    (only.start() == 0 && only.end() == sum.len()).then(|| price_in(sum))?
}

/// Whether the title says that the thing is free, not its delivery.
fn is_free(title: &str) -> bool {
    let title = title.to_lowercase();
    let words = [
        "darmo",
        "bezpłatn",
        "gratis",
        "gratuit",
        "kostenlos",
        "umsonst",
        "for free",
        "is free",
        "- free",
        "free game",
    ];
    let delivery = [
        "dostaw",
        "wysył",
        "versand",
        "lieferung",
        "livraison",
        "delivery",
        "shipping",
        "click",
        "c&c",
        "s&h",
    ];
    words.iter().any(|word| {
        title.match_indices(word).any(|(at, _)| {
            // ("FreeIPA", "darmową dostawą")
            let after = &title[at + word.len()..];
            let rest = after.trim_start_matches(char::is_alphabetic);
            let whole = after.len() == rest.len() || !word.ends_with("free");
            whole
                && !delivery
                    .iter()
                    .any(|what| rest.trim_start().starts_with(what))
        })
    })
}

pub fn of(entry: &Value) -> Said {
    let offer = get(entry, "offer");
    let status = js::trimmed_str(get(offer, "status")).unwrap_or_default();
    if status.starts_with("Free") {
        return Said {
            price: Some(0.0),
            off: Some(100.0),
        };
    }
    if let Some((price, off)) = crate::price::watched(entry) {
        return Said { price, off };
    }
    let title = js::trimmed_str(get(entry, "title")).unwrap_or_default();
    let text = js::trimmed_str(get(entry, "contentText")).unwrap_or_default();
    // (A new game: "Free", "49,47 zł (−29%)".)
    let costs = js::trimmed_str(get(offer, "now")).unwrap_or_default();
    let now = match costs {
        "Free" => Some(0.0),
        _ => price_in(costs),
    };
    let price = now.or_else(|| first_line(text)).or_else(|| price_in(title));
    let sale = status.strip_prefix("Sale −");
    let sale = sale.and_then(|percent| percent.strip_suffix('%')?.parse().ok());
    let off = sale.or_else(|| percent_in(costs));
    let off = off.or_else(|| percent_in(title));
    if off.is_none() && now.is_none() && first_line(text).is_none() && is_free(title) {
        return Said {
            price: Some(0.0),
            off: Some(100.0),
        };
    }
    Said { price, off }
}

/// The `offer.status` of a deal whose page says that it is over (`deal.rs`).
pub const ENDED: &str = "Ended";

/// Whether what an entry offers is over: its page says so, or its end has
/// passed while it waited for its post.
pub fn is_over(entry: &Value, now_ms: i64) -> bool {
    let offer = get(entry, "offer");
    let until = js::trimmed_str(get(offer, "until")).and_then(crate::text::parse_date_str);
    // (Of some only the day is known: they end with it.)
    let day = match get(offer, "day") == true {
        true => 24 * 3_600_000,
        false => 0,
    };
    get(offer, "status") == ENDED
        || until.is_some_and(|until| until.timestamp_millis() + day <= now_ms)
}

/// Whether it has yet to begin: many deals are shared days before.
pub fn is_later(entry: &Value, now_ms: i64) -> bool {
    let starts = js::trimmed_str(get(get(entry, "offer"), "starts"));
    let starts = starts.and_then(crate::text::parse_date_str);
    starts.is_some_and(|starts| starts.timestamp_millis() > now_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Title, first line of the text (`~`: none of a deal), price, discount.
    const REAL: &str = "\
213° - Kurtka puchowa Patagonia (XS-XL) | bestsecret ¦ **473,25zł - BestSecret** ¦ 473.25 ¦
Vivo X500 Pro Max 12/512GB ¦ **5 999zł - x-kom** ¦ 5999 ¦
112° - Longines HydroConquest 39mm ¦ **£1,500 - Fraser Hart** ¦ 1500 ¦
[Xbox Store] Mafia: Definitive Edition (Xbox One / Series X|S) -85% ¦ **£5.24 - Xbox** ¦ 5.24 ¦ 85
4-Pk 2.6-Oz Degree Men's Ultra Fresh Deodorant $7.80 w/ S&S ¦ ~ ¦ 7.8 ¦
3-Pc SUZUME Torque Wrench Set (1/4\", 3/8\", 1/2\") $52.30 + Free S&H ¦ ~ ¦ 52.3 ¦
Mysz SMX Bonobo V2 za 49,99 zł (70 zł taniej) w x-kom ¦ ~ ¦ 49.99 ¦
Laphroaig (0,7l, 40% Vol.) inkl. Glas für 29,99€ (42,85€/l) @ Kaufland ¦ **Kaufland** ¦ 29.99 ¦
Factorio −20%: 28 € ¦ ~ ¦ 28 ¦ 20
Konsola Steam Deck 512 GB: 1 700 zł ¦ ~ ¦ 1700 ¦
The Escapists 2 ~ 1,99€ | Nintendo Switch | JPN 1,24€ ¦ **Nintendo eShop** ¦ 1.99 ¦
137° - Puma Sky Runner Trainer - Free Click & Collect ¦ **£22 - Footasylum** ¦ 22 ¦
451° - Ikea 75 zł mniej przy zakupach za 250 zł dla wybranych ¦ **IKEA** ¦ ¦
£25 off First Time Fast Charging ¦ **Fastned** ¦ ¦
133° - 10€ offerts en bon d'achat par tranche de 30€ ¦ **Carrefour** ¦ ¦
Amazon: Coca Cola Brand Soda Spend $40, Get $10 Off + Free S&H ¦ ~ ¦ ¦
104° - Lush 50% Off Sale - selected items ¦ **LUSH** ¦ ¦ 50
Zimowa wyprzedaż GOG do -95% ¦ ~ ¦ ¦ 95
Ruter TP-Link Archer BE700 Wi-Fi 7 1500Mb/s ¦ ~ ¦ ¦
40% Vol. Whisky ¦ ~ ¦ ¦
Together After Dark gra za darmo na PC ¦ **Epic Games** ¦ 0 ¦ 100
145° - Shatterwall gratuit sur Meta Quest ¦ **Meta** ¦ 0 ¦ 100
287° - Bezpłatny skibus w Szczyrku ¦ ~ ¦ 0 ¦ 100
DREDGE - 2 DARMOWE DLC - Steam/Nintendo Switch ¦ **Steam** ¦ 0 ¦ 100
Buty z darmową dostawą, kawa gratis dostawa ¦ ~ ¦ ¦
INTERPOL-Led Operation Seizes $142 Million ¦ ~ ¦ ¦
Our $100M Series B ¦ ~ ¦ ¦
Global Games Market Value Stands at $216.9B ¦ ~ ¦ ¦
ipacta: A Lightweight Certificate Authority for FreeIPA ¦ ~ ¦ ¦";

    #[test]
    fn prices_of_real_deals() {
        for line in REAL.lines() {
            let parts: Vec<&str> = line.split('¦').map(str::trim).collect();
            let [title, text, price, off] = parts[..] else {
                panic!("{line}");
            };
            let said = of(&json!({ "title": title, "contentText": text }));
            assert_eq!(said.price, price.parse().ok(), "{title}");
            assert_eq!(said.off, off.parse().ok(), "{title}");
        }
        assert_eq!(REAL.lines().count(), 29);
    }

    #[test]
    fn an_offer_that_is_over() {
        let offer = |offer: Value| json!({ "title": "X", "offer": offer });
        let at = |time: &str| {
            crate::text::parse_date_str(time)
                .unwrap()
                .timestamp_millis()
        };
        let until = offer(json!({ "status": "Free now", "until": "2026-12-26T16:00:00.000Z" }));
        assert!(!is_over(&until, at("2026-12-26T15:59:00Z")));
        assert!(is_over(&until, at("2026-12-26T16:00:00Z")));
        let day =
            offer(json!({ "status": "When", "until": "2026-12-26T00:00:00.000Z", "day": true }));
        assert!(!is_over(&day, at("2026-12-26T20:00:00Z")));
        assert!(is_over(&day, at("2026-12-27T00:00:00Z")));
        assert!(is_over(
            &offer(json!({ "status": ENDED, "until": null })),
            0
        ));
        assert!(!is_over(
            &offer(json!({ "status": "Sale −9%", "until": null })),
            i64::MAX
        ));
        assert!(!is_over(&json!({ "title": "X" }), i64::MAX));
    }

    #[test]
    fn what_the_sources_know() {
        let of = |entry: Value| {
            let said = of(&entry);
            (said.price, said.off)
        };
        let sale = json!({ "title": "ELDEN RING −35%: 161,85 zł",
            "offer": { "status": "Sale −35%", "price": "249,00 zł" } });
        assert_eq!(of(sale), (Some(161.85), Some(35.0)));
        let deal = json!({ "title": "Verbatim SSD", "contentText": "**reichelt**",
            "offer": { "status": "Sale −9%", "now": "120,89€", "price": "132,99€" } });
        assert_eq!(of(deal), (Some(120.89), Some(9.0)));
        let new =
            |now: &str| json!({ "title": "SMITE 2", "offer": { "status": "Out now", "now": now } });
        assert_eq!(of(new("49,47 zł (−29%)")), (Some(49.47), Some(29.0)));
        assert_eq!(of(new("Free")), (Some(0.0), None));
        let free =
            json!({ "title": "Memoria", "offer": { "status": "Free now", "price": "$19.99" } });
        assert_eq!(of(free), (Some(0.0), Some(100.0)));
        let drop = json!({ "title": "📉 SSD: 393,34 zł", "watched": ["https://a.example", "393.34 PLN"],
            "was": "427.14 PLN" });
        assert_eq!(of(drop), (Some(393.34), Some(8.0)));
        let rise = json!({ "title": "📈 SSD: 440 zł", "watched": ["https://a.example", "440 PLN"], "was": "400 PLN" });
        assert_eq!(of(rise), (Some(440.0), Some(-10.0)));
        let first = json!({ "title": "SSD: 440 zł", "watched": ["https://a.example", "440 PLN"] });
        assert_eq!(of(first), (Some(440.0), None));
        assert_eq!(of(json!({ "title": "Update 1.2" })), (None, None));
    }
}
