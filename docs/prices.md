# Prices, ads, flats, events: pages without a feed

*[Polska wersja](prices.pl.md)*

Many pages without a feed say what they show a second time, as data for search engines
([schema.org](https://schema.org/) in `<script type="application/ld+json">`). XFeeder reads that
(`src/page_list.rs`, `src/price.rs`), so the address of the page is enough. The addresses below were
tried on 2026-12-25.

## The price of one thing

Put the page of the product in `RSS`. Its first check only notes the price. From then on there is a
post when the price changes, when the thing is sold out, and when it is there again:

> 📉 **Lexar NM790 2TB: 1,599 zł**
> **Before:** 1,743 zł (−8%)
> The lowest price since 3 November 2026

The servers of some shops do not agree on a price, and others try several. One that was posted within
the last day comes again only when it stays for six hours; "sold out" and "available again" come twice
a day, and then only when it stays so for an hour.

| Shop | An address |
|---|---|
| Skąpiec: the lowest price of all shops it knows | `https://www.skapiec.pl/site/cat/1/comp/932562482` |
| allkeyshop: the lowest price of the shops with game keys | `https://www.allkeyshop.com/blog/buy-baldurs-gate-3-cd-key-compare-prices/` |
| Morele, ProLine, Sferis | `https://www.morele.net/dysk-ssd-lexar-nm790-2tb-m-2-2280-pci-e-x4-gen4-nvme-lnm790x002t-rnnng-12848184/`, `https://proline.pl/sapphire-radeon-rx-9060-xt-pulse-16gb-pci-e-gddr6-11350-03-20g-p8209861`, `https://www.sferis.pl/karta-graf-sapphire-pulse-rx-9060-xt-gaming-16gb-i579563` |
| Xbox | `https://www.xbox.com/pl-PL/games/store/elden-ring/9p3j32ctxlrz` |
| PlayStation Store | the page of a game under `https://store.playstation.com/pl-pl/` |
| GOG | `https://www.gog.com/en/game/cyberpunk_2077` |
| Nintendo | a product under `https://www.nintendo.com/us/store/products/` |
| IKEA | `https://www.ikea.com/pl/pl/p/billy-regal-bialy-00263850/` |
| Shops that run on Shopify | `https://jsaux.com/products/steam-deck-docking-station`; `?variant=…` in the address picks one variant |

Games on Steam have [sources of their own](configuration.md), with the price in your currency.

## Lists: ads, flats, shelves, events

Put the page with the list in `RSS`, best sorted by the newest. What is new on it is posted, with the
price, the place, the condition and the picture:

| What | An address |
|---|---|
| OLX | `https://www.olx.pl/elektronika/gry-konsole/q-steam-deck/?search%5Border%5D=created_at:desc` |
| Allegro Lokalnie | `https://allegrolokalnie.pl/oferty/q/steam%20deck?sort=startingTime-desc` |
| Sprzedajemy.pl | `https://sprzedajemy.pl/elektronika` |
| Flats: Gratka, Domiporta, Nieruchomości-online, Morizon | `https://gratka.pl/nieruchomosci/mieszkania/krakow?sort=newest`, `https://www.domiporta.pl/mieszkanie/sprzedam/malopolskie/krakow?SortingOrderDirection=InsertionDateDescending`, `https://www.nieruchomosci-online.pl/szukaj.html?3,mieszkanie,sprzedaz,,Kraków`, `https://www.morizon.pl/mieszkania/krakow/` |
| Jobs: Aplikuj.pl | `https://www.aplikuj.pl/praca/krakow` |
| A shelf of a shop: Morele, refurbished Macs of Apple | `https://www.morele.net/kategoria/dyski-ssd-518/`, `https://www.apple.com/pl/shop/refurbished/mac` |
| Events, with the day and the place | `https://www.ebilet.pl/muzyka`, `https://www.eventbrite.com/d/poland--gda%C5%84sk/events/`, `https://www.meetup.com/find/pl--gda%C5%84sk/`; the page of a town on Songkick |
| Films in cinemas | `https://www.rottentomatoes.com/browse/movies_in_theaters` |

An ad that comes in at the end of a long page is not posted: others were sold, and it moved up from
the next page.

## Words after `#`

They stand at the end of the address, separated by commas, and stay in XFeeder: the site does not see
them.

| Word | What it does |
|---|---|
| `#max=1500` | Only what costs 1500 or less. For the page of one thing: a post when the price gets there. |
| `#min=200` | Only what costs 200 or more. |
| `#step=5` | Only changes of 5 % or more, counted from the price of the last post. Without it 1 %: shops of keys change theirs by cents all day. `#step=0`: every change. |
| `#prices` | A thing on a list comes again when its price changes. |
| `#list` | The list of a page that is about one thing. |
| `#links` | The links of a page of news, not its data ([pages.md](pages.md)). |

`https://www.olx.pl/…/q-steam-deck/?search%5Border%5D=created_at:desc#max=1500,min=500`

With any of these words the page itself is read also where it names a feed; without them its feed goes
first, as before.

## In a channel

```json
{
  "Prices": {
    "Webhook": "${DISCORD_WEBHOOK_PRICES}",
    "TimeChecker": 60,
    "RSS": [
      "https://www.skapiec.pl/site/cat/1/comp/932562482",
      "https://www.gog.com/en/game/cyberpunk_2077"
    ],
    "Filters": { "Include": ["Price drop", "Available again"], "Fields": ["categories"] }
  }
}
```

The categories of such posts are `Price drop`, `Price rise`, `Lowest price` (it has not been cheaper
since XFeeder looks at it; from the second day on), `Sold out` and `Available again`; those of a list
are the words of the page (`Offer`, `Product`, `Event`). `"Include": ["Lowest price"]` alone is the
quietest channel for prices. Once an hour is enough for them, and kind to the shop.

## Which pages can be read

`xfeeder preview ADDRESS` shows it. Not all have such data, and some let no program in at all: of 51
lists that answered, 16 had it, and so did 16 of 22 shops. For the others there are
[`HtmlLists`](configuration.md) with the selectors of the page. `Settings.PageLists: false` switches all
of this off.
