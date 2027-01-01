//! The page of a deal on the Pepper sites (`FullText`): pepper.pl, mydealz.de,
//! hotukdeals.com, dealabs.com and the others. Their feeds give 130 characters
//! of what a deal says. The page has all of it in the data for its own
//! scripts, and with it what a reader looks for: the code, the next best
//! price, the end. A page that asks first for a check of the browser gives
//! nothing, and the text of the feed stays.
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use crate::js::{self, get};
use crate::words::pick;

/// What a page says about its deal.
pub struct Deal {
    pub html: String,
    /// For the line above the text (`offer_line`): the discount and the end.
    pub offer: Option<Value>,
}

/// The first address with a page, and how its site writes prices: what
/// stands before and after, the sign between thousands and before cents.
const SITES: [(&str, &str, &str, char, char); 7] = [
    ("mydealz.de", "", "€", '.', ','),
    ("preisjaeger.at", "", "€", '.', ','),
    ("chollometro.com", "", "€", '.', ','),
    ("dealabs.com", "", "€", ' ', ','),
    ("hotukdeals.com", "£", "", ',', '.'),
    ("pepper.pl", "", "zł", ' ', ','),
    ("nl.pepper.com", "€", "", '.', ','),
];

/// The data of a page. (All else in it is passed over, not kept.)
#[derive(Deserialize)]
struct State {
    #[serde(rename = "threadDetail")]
    deal: Value,
}

/// The deal of a page, `None` when it is none of these sites'.
pub fn of(html: &str, address: &str) -> Option<Deal> {
    const DATA: &str = "window.__INITIAL_STATE__ = ";
    let page = Url::parse(address).ok()?;
    let host = page.host_str()?.trim_start_matches("www.");
    let site = SITES.iter().find(|(site, ..)| *site == host)?;
    let data = &html[html.find(DATA)? + DATA.len()..];
    let mut data = serde_json::Deserializer::from_str(data);
    let State { deal } = State::deserialize(&mut data).ok()?;
    let text = get(get(&deal, "threadDetails"), "preparedHtmlDescription");
    let title = js::trimmed_str(get(&deal, "title")).unwrap_or_default();
    let text = without_copies(shown(js::trimmed_str(text)?, &page), title);
    let amount = |key: &str| get(&deal, key).as_f64().filter(|sum| *sum > 0.0);
    let money = |sum: f64| money(sum, site);
    let price = amount("price");
    let next = amount("nextBestPrice").filter(|next| price.is_some_and(|price| price < *next));
    let time = |key: &str| {
        let at = get(get(&deal, key), "timestamp").as_i64()?;
        chrono::DateTime::from_timestamp(at, 0).filter(|_| at > 0)
    };
    let (starts, until) = (time("startDate"), time("endDate"));
    // (Shared days before: "Nur am Montag, 11.01.")
    let shared = get(&deal, "publishedAt").as_i64();
    let later = starts.is_some_and(|at| shared.is_some_and(|shared| shared < at.timestamp()));
    let less = price
        .zip(next)
        .map(|(price, next)| crate::price::percent_off(price, next));
    let over = get(&deal, "isExpired").as_bool() == Some(true);
    let offer = (less.is_some() || until.is_some() || over || later).then(|| {
        let status = match less {
            _ if over => crate::bargain::ENDED.to_string(),
            Some(percent) if percent >= 1.0 => format!("Sale −{percent}%"),
            _ => "On sale now".to_string(),
        };
        let mut offer = json!({
            "status": status,
            "until": until.filter(|_| !over).map(crate::text::iso),
            "now": price.map(money),
            "price": next.map(money),
        });
        if let Some(starts) = starts.filter(|_| later && !over) {
            offer["starts"] = json!(crate::text::iso(starts));
        }
        offer
    });
    // Its first line: the price and the shop as in the feed, the code, what
    // the delivery costs.
    let shop = js::trimmed_str(get(get(&deal, "merchant"), "merchantName"));
    let free = get(&deal, "price").as_f64() == Some(0.0) && !only_less(title);
    let price = match price.map(money) {
        Some(_) if offer.is_some() => None,
        None if free => Some(pick("Free", "Za darmo").to_string()),
        price => price,
    };
    let less = match amount("percentage") {
        Some(percent) => Some(format!("−{percent}%")),
        None => amount("priceDiscount").map(|sum| format!("−{}", money(sum))),
    };
    let first: Vec<String> = [price, less, shop.map(str::to_string)]
        .into_iter()
        .flatten()
        .collect();
    let first = (!first.is_empty()).then(|| escape(&first.join(" - ").replace('*', "")));
    let hidden = get(&deal, "isVoucherCodeHidden").as_bool() == Some(true);
    let code = js::trimmed_str(get(&deal, "voucherCode")).filter(|_| !hidden);
    let code = code.map(|code| match is_code(code) {
        true => format!("{} <code>{}</code>", pick("Code:", "Kod:"), escape(code)),
        false => escape(code),
    });
    let delivery = get(get(&deal, "shipping"), "price").as_f64();
    let delivery = delivery.filter(|sum| *sum > 0.0).map(money);
    let delivery = delivery.map(|sum| format!("{} {sum}", pick("delivery", "dostawa")));
    let more: Vec<String> = [code, delivery].into_iter().flatten().collect();
    let line = match (first, more.is_empty()) {
        (None, true) => return Some(Deal { html: text, offer }),
        (None, false) => more.join(" · "),
        // (A heading, as in the feed.)
        (Some(first), true) => format!("<b>{first}</b>"),
        (Some(first), false) => format!("**{first}** · {}", more.join(" · ")),
    };
    let html = format!("<p>{line}</p>{text}");
    Some(Deal { html, offer })
}

/// A text without what its author copied along: the title once more as its
/// first line, the headings of Amazon's page around the description ("About
/// this item"; "Customer Reviews" was the last line of every eleventh deal)
/// or over his pictures, which a post does not have ("Preisverlauf"), and the
/// description a second time.
fn without_copies(html: String, title: &str) -> String {
    const ABOUT: [&str; 7] = [
        "about this item",
        "à propos de ce produit",
        "à propos de cet article",
        "a propos de cet article",
        "info zu diesem artikel",
        "informationen zu diesem artikel",
        "informacje o tym produkcie",
    ];
    const REVIEWS: [&str; 17] = [
        "customer reviews",
        "commentaires client",
        "commentaires clients",
        "kundenrezensionen",
        "opinie o produkcie",
        "opinie klientów",
        "opiniones de clientes",
        "recensioni clienti",
        "klantenrecensies",
        "bewertungen",
        "reviews",
        "opinie",
        "preisverlauf",
        "price history",
        "historique des prix",
        "historia cen",
        "weitere infos",
    ];
    static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)</?(?:p|br|div|[uo]l|li|h[1-6]|blockquote|t[rdh])(?-u:\b)[^>]*>")
            .expect("static")
    });
    let mut pieces = Vec::new();
    let mut from = 0;
    let end = html.len()..html.len();
    for tag in BLOCK.find_iter(&html).map(|tag| tag.range()).chain([end]) {
        let text = crate::text::strip_html(&html[from..tag.start]);
        // ("(y)" is a thumb, no word.)
        let text = crate::typed::smileys(&text).unwrap_or(text);
        let words = crate::once::words(&text);
        if !words.is_empty() {
            pieces.push((from..tag.start, words));
        }
        from = tag.end;
    }
    let title = crate::once::words(title);
    let is_title = |words: &str| {
        words == title
            || words.chars().count() >= 25
                && title
                    .strip_prefix(words)
                    .is_some_and(|rest| rest.starts_with(' '))
    };
    let count = pieces.len();
    // Lines that stand there a second time, in the same order.
    let mut again = vec![false; count];
    for at in 1..count {
        for before in 0..at {
            let same = (0..count - at)
                .take_while(|next| {
                    before + next < at && pieces[before + next].1 == pieces[at + next].1
                })
                .count();
            let length: usize = pieces[at..at + same].iter().map(|(_, w)| w.len()).sum();
            if same >= 2 && length >= 40 {
                again[at..at + same].fill(true);
            }
        }
    }
    let reviews = |words: &str| REVIEWS.contains(&words);
    let last = pieces.iter().rev().take_while(|(_, words)| reviews(words));
    let last = count - last.count();
    let mut out = html.clone();
    for (at, (piece, words)) in pieces.iter().enumerate().rev() {
        if at >= last || again[at] || at == 0 && is_title(words) || ABOUT.contains(&words.as_str())
        {
            out.replace_range(piece.clone(), "");
        }
    }
    out
}

/// A sale of many things has no price of its own, and some authors write 0:
/// "Lush 50% Off Sale - selected items", "£25 off First Time Fast Charging".
fn only_less(title: &str) -> bool {
    const FREE: [&str; 11] = [
        "free",
        "gratis",
        "gratuit",
        "kostenlos",
        "umsonst",
        "darmo",
        "100%",
        "100 %",
        "0€",
        "0 €",
        "£0",
    ];
    const LESS: [&str; 9] = [
        "off",
        "rabatt",
        "rabat",
        "réduction",
        "remise",
        "descuento",
        "korting",
        "taniej",
        "zniżki",
    ];
    let title = title.to_lowercase();
    let mut words = title.split(|c: char| !c.is_alphabetic());
    !FREE.iter().any(|free| title.contains(free))
        && (title.contains('%') || words.any(|word| LESS.contains(&word)))
}

/// In the place of the code some authors write what to do ("30% coupon", "€12 off
/// in the basket"): several words, one of them of small letters.
fn is_code(said: &str) -> bool {
    let word = |part: &str| {
        part.chars().count() > 2
            && part.chars().all(|c| c.is_alphabetic() || c == '-')
            && part.chars().skip(1).any(char::is_lowercase)
    };
    let mut parts = said.split_whitespace();
    // ("-15,96%")
    let less = said.ends_with('%') && !said.contains(char::is_alphabetic);
    !less && (parts.clone().count() < 2 || !parts.any(word))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// 1277.05 as 1.277,05€ or £1,277.05.
fn money(sum: f64, site: &(&str, &str, &str, char, char)) -> String {
    let (_, before, after, thousands, cents) = site;
    let all = (sum * 100.0).round() as u64;
    let whole = (all / 100).to_string();
    let mut out = before.to_string();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) {
            out.push(*thousands);
        }
        out.push(digit);
    }
    if !all.is_multiple_of(100) {
        out += &format!("{cents}{:02}", all % 100);
    }
    out + after
}

/// What the author wrote, without what only the site's scripts understand:
/// links are buttons there, smileys and videos empty elements.
fn shown(html: &str, page: &Url) -> String {
    use crate::text::{decode_entities, names_another_site, replace_elements};
    let any = |_: &str| true;
    let attribute = |tag: &str, name: &str, quote: char| {
        let value = tag.split_once(&format!("{name}={quote}"))?.1;
        Some(decode_entities(value.split_once(quote)?.0))
    };
    let html = replace_elements(
        html,
        |name| name == b"button",
        any,
        |button| {
            let data = attribute(button.tag, "data-c-link", '"')
                .or_else(|| attribute(button.tag, "data-cloak-link", '"'))
                .and_then(|data| serde_json::from_str::<Value>(&data).ok());
            let path = data.as_ref().and_then(|data| get(data, "path").as_str());
            // " visit threaddesc 2901466 12426144", "https:  shop.example a"
            let address = path.map(|path| path.replace(' ', "/"));
            let address = address.and_then(|address| page.join(&address).ok());
            let Some(address) = address.filter(|address| address.scheme() == "https") else {
                return Some(button.inner.to_string());
            };
            // "brickmerge.de/422…9-1", "wizzair.com": where the button leads,
            // by an address of this site, which counts who goes there. The
            // first is cut.
            let text = crate::text::strip_html(button.inner);
            let text = text.trim();
            let cut = text.contains('…') && text.contains('/');
            let counted = address.host_str() == page.host_str();
            let is_site = !text.contains(char::is_whitespace)
                && (cut || counted && names_another_site(text, address.as_str()));
            let site = text
                .trim_start_matches("https://")
                .trim_start_matches("http://");
            Some(match site.split('/').next().filter(|_| is_site) {
                Some(site) => format!("<a href=\"{address}\">→ {}</a>", escape(site)),
                None => format!("<a href=\"{address}\">{}</a>", button.inner),
            })
        },
    );
    let html = replace_elements(
        &html,
        |name| name == b"i",
        |rest| rest.contains("emoji"),
        |smiley| Some(attribute(smiley.tag, "title", '"').unwrap_or_default()),
    );
    let video = |tag: &str| {
        let data = attribute(tag, "data-video", '\'').or_else(|| attribute(tag, "data-video", '"'));
        let data: Value = serde_json::from_str(&data?).ok()?;
        let player = get(&data, "src").as_str()?;
        Some(format!("<iframe src=\"{player}\"></iframe>"))
    };
    let html = replace_elements(
        &html,
        |name| name == b"div",
        |rest| rest.contains("data-video="),
        |player| video(player.tag),
    );
    html.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page as on 2026-12-25, shortened.
    fn page(deal: Value) -> String {
        let state = json!({ "widgets": { "threads": [] }, "threadDetail": deal, "comments": {} });
        let state = state.to_string().replace('<', "\\u003C");
        format!(
            "<html><head><title>x</title></head><body><script>var a = 1;\n\
             window.__INITIAL_STATE__ = {state};\n window.b = {{}};</script></body></html>"
        )
    }

    fn text(address: &str, deal: Value) -> (String, Value) {
        let deal = of(&page(deal), address).unwrap();
        (
            crate::parsers::rich(&deal.html),
            deal.offer.unwrap_or(Value::Null),
        )
    }

    #[test]
    fn a_deal_with_all_it_can_have() {
        let (said, offer) = text(
            "https://www.mydealz.de/deals/lego-2901466",
            json!({
                "type": "Deal", "price": 106.91, "nextBestPrice": 1124.9, "percentage": 0,
                "voucherCode": "Neujahr15", "isVoucherCodeHidden": false,
                "merchant": { "merchantName": "Alternate" }, "isExpired": false,
                "shipping": { "price": 5.99, "isFree": false },
                "endDate": { "timestamp": 1798412340 },
                "threadDetails": { "preparedHtmlDescription":
                    "<p>Ihr bekommt das Set f\u{fc}r <strong>107€</strong>. \
                     <i class=\"emoji emoji--type-thumb\" title=\"(y)\"></i></p><p>\
                     <button class=\"link\" data-handler=\"c-link\" data-c-link=\"{&quot;path&quot;:&quot; visit threaddesc 1 2&quot;}\">\
                     brickmerge.de/422&hellip;9-1</button><br />Siehe \
                     <button class=\"link\" data-c-link=\"{&quot;path&quot;:&quot;https:  shop.example a?b=1&quot;}\">den Shop</button> auf \
                     <button class=\"link\" data-c-link=\"{&quot;path&quot;:&quot; visit threaddesc 1 3&quot;}\">shop.example</button></p>\
                     <div class=\"userHtml-videoDummy\" data-handler=\"video\" data-video='{\"src\":\"//www.youtube-nocookie.com/embed/ez9gA9rWqL9\"}'></div>" },
            }),
        );
        assert_eq!(
            said,
            "**Alternate** · Code: `Neujahr15` · delivery 5,99€\n\
             Ihr bekommt das Set für 107€. (y)\n\
             [→ brickmerge.de](https://www.mydealz.de/visit/threaddesc/1/2)\n\
             Siehe [den Shop](https://shop.example/a?b=1) auf \
             [→ shop.example](https://www.mydealz.de/visit/threaddesc/1/3)\n\
             [YouTube video](https://youtu.be/ez9gA9rWqL9)"
        );
        assert_eq!(
            offer,
            json!({ "status": "Sale −90%", "until": "2026-12-27T22:59:00.000Z",
                    "now": "106,91€", "price": "1.124,90€" })
        );
    }

    /// Seen on 25 December 2026.
    #[test]
    fn what_stands_in_the_place_of_a_code() {
        for code in [
            "XMAS26",
            "Neujahr15",
            "nowyrok",
            "XMASS30 + GSG27HP",
            "GSG27HP / XMASS30",
        ] {
            assert!(is_code(code), "{code}");
        }
        for note in [
            "rabat 50zl po dodaniu do koszyka",
            "CB-Code verwenden",
            "30% Coupon",
            "12 € Sovendus-Gutscheincode erstellen",
        ] {
            assert!(!is_code(note), "{note}");
        }
    }

    #[test]
    fn a_deal_with_less() {
        let uk = "https://www.hotukdeals.com/deals/watch-1";
        let about = json!({ "preparedHtmlDescription": "A watch." });
        let shop = json!({ "merchantName": "Goldsmiths" });
        for (deal, shown, offer) in [
            (
                json!({ "price": 1499.99, "merchant": shop, "threadDetails": about }),
                "**£1,499.99 - Goldsmiths**\nA watch.",
                Value::Null,
            ),
            (
                json!({ "price": 0, "merchant": shop, "threadDetails": about, "isExpired": true,
                        "endDate": { "timestamp": 0 }, "nextBestPrice": 0.01 }),
                "**Free - Goldsmiths**\nA watch.",
                json!({ "status": "Ended", "until": null, "now": null, "price": null }),
            ),
            // Nothing here is free: the author had to write some price.
            (
                json!({ "price": 0, "title": "Lush 50% Off Sale - selected items", "merchant": shop,
                        "threadDetails": about, "shipping": { "price": 3.95 } }),
                "**Goldsmiths** · delivery £3.95\nA watch.",
                Value::Null,
            ),
            // A voucher: no price, its code is behind a button.
            (
                json!({ "price": null, "percentage": 20, "voucherCode": "X", "merchant": null,
                        "isVoucherCodeHidden": true, "threadDetails": about }),
                "**−20%**\nA watch.",
                Value::Null,
            ),
            (
                json!({ "price": 9, "endDate": { "timestamp": 1798412340 }, "threadDetails": about }),
                "A watch.",
                json!({ "status": "On sale now", "until": "2026-12-27T22:59:00.000Z", "now": "£9",
                        "price": null }),
            ),
            // Shared on 26 December, for a week in January, and one that had begun before.
            (
                json!({ "price": 9, "publishedAt": 1798276896, "threadDetails": about,
                        "startDate": { "timestamp": 1799650800 } }),
                "A watch.",
                json!({ "status": "On sale now", "until": null, "now": "£9", "price": null,
                        "starts": "2027-01-11T07:00:00.000Z" }),
            ),
            (
                json!({ "price": 9, "publishedAt": 1798276896, "threadDetails": about,
                        "startDate": { "timestamp": 1798153260 } }),
                "**£9**\nA watch.",
                Value::Null,
            ),
        ] {
            assert_eq!(text(uk, deal), (shown.to_string(), offer));
        }
    }

    /// Of 671 deals 61 ended so, and 46 began with their title.
    #[test]
    fn a_text_without_what_was_copied_along() {
        let uk = "https://www.hotukdeals.com/deals/balm-1";
        for (title, html, shown) in [
            (
                "Lip Smacker, Snow White Apple Case",
                "<p>• A <b>fun</b> case</p><p>Customer Reviews</p>",
                "• A fun case",
            ),
            (
                "Echo Dot (5th Gen), Glacier White",
                "<p><strong>Echo Dot (5th Gen) – Glacier White</strong><br>About this item</p><ul><li>One</li></ul><h2>Commentaires client </h2><p> </p>",
                "• One",
            ),
            // Over pictures of the two.
            (
                "Xbox Elite Controller Series 2",
                "<p>Bis zu 40 Stunden<br><br><strong>Preisverlauf</strong><br><img src=\"1.png\"><br><strong>Bewertungen</strong><br><img src=\"2.png\"></p>",
                "Bis zu 40 Stunden",
            ),
            (
                "Haier H55S80GUF 55 inch QLED 4K TV - w/Code",
                "Haier H55S80GUF 55 inch QLED 4K TV<br>£269 with code SAVE80",
                "£269 with code SAVE80",
            ),
            (
                "Oven Cleaner",
                "<p>Keeps the oven clean from grease<br>Removes tough grime<br>Item form: liquid<br>Keeps the oven clean from grease<br>Removes tough grime<br>For ovens</p>",
                "Keeps the oven clean from grease\nRemoves tough grime\nItem form: liquid\nFor ovens",
            ),
            (
                "50% zwrotu na kartę w @auchan",
                "50% zwrotu na kartę w @auchan (y)<br>Do niedzieli",
                "Do niedzieli",
            ),
            // More than the title, a short beginning of it, a word about them.
            (
                "Lyles golden syrup 454g instore",
                "<p>Lyles golden syrup 454g from £1.74<br>Asda</p>",
                "Lyles golden syrup 454g from £1.74\nAsda",
            ),
            (
                "Persona Collection",
                "Persona<br>Customer Reviews: 4.7",
                "Persona\nCustomer Reviews: 4.7",
            ),
        ] {
            let about = json!({ "preparedHtmlDescription": html });
            let deal = json!({ "title": title, "merchant": { "merchantName": "Shop" }, "threadDetails": about });
            assert_eq!(text(uk, deal).0, format!("**Shop**\n{shown}"));
        }
    }

    #[test]
    fn a_sale_is_not_free() {
        for less in [
            "Lush 50% Off Sale - selected items",
            "£25 off First Time Fast Charging",
            "[REWE Reisen] 15 % Rabatt auf Hotelreisen",
            "Wszystkie buty 40 zł taniej",
        ] {
            assert!(only_less(less), "{less}");
        }
        for free in [
            "Memoria (Wersja cyfrowa - GOG)",
            "Dawn Girl: An absolutely gripping thriller - Kindle Book",
            "Udemy course 100% off",
            "VST Bloom Ensemble Strings Lite kostenlos mit 100€ Rabatt",
            "Audible 3 mois gratuits (-100%)",
            "Gra za darmo zamiast 50% taniej",
            "Offline maps for Android",
        ] {
            assert!(!only_less(free), "{free}");
        }
    }

    #[test]
    fn other_pages_are_none() {
        let deal = || json!({ "threadDetails": { "preparedHtmlDescription": "A." } });
        assert!(of(&page(deal()), "https://www.dealabs.com/bons-plans/a-1").is_some());
        assert!(of(&page(deal()), "https://dealabs.example/a-1").is_none());
        let at = "https://www.dealabs.com/bons-plans/a-1";
        for page in [
            String::new(),
            "window.__INITIAL_STATE__ = {\"threadDetail\":".to_string(),
            "window.__INITIAL_STATE__ = null;".to_string(),
            page(json!({ "threadDetails": { "preparedHtmlDescription": " " } })),
            page(Value::Null),
        ] {
            assert!(of(&page, at).is_none(), "{page}");
        }
    }

    #[test]
    fn prices_as_each_site_writes_them() {
        for (host, shown) in [
            ("mydealz.de", "22.749,99€"),
            ("dealabs.com", "22 749,99€"),
            ("hotukdeals.com", "£22,749.99"),
            ("pepper.pl", "22 749,99zł"),
            ("nl.pepper.com", "€22.749,99"),
        ] {
            let site = SITES.iter().find(|(site, ..)| *site == host).unwrap();
            assert_eq!(money(22749.99, site), shown);
            assert_eq!(
                money(5.0, site)
                    .chars()
                    .filter(char::is_ascii_digit)
                    .count(),
                1
            );
        }
    }
}
