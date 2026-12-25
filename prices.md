# Prices, ads, flats, jobs, events: pages without a feed

[← Index](README.md) · [Polski](prices.pl.md)

Checked on **2026-12-25** with plain public GET requests, without a key or a login; before each page its `robots.txt`. These pages have no feed, but they tell search engines what they show ([schema.org](https://schema.org/)), and XFeeder (branch `Beta`, `Settings.PageLists`) reads just that. The address in `RSS` is enough; the words after `#` are described in [docs/prices.md](https://github.com/yhymid/XFeeder/blob/Beta/docs/prices.md).

## The price of one thing

There is a post when the price changes, when the thing is sold out and when it is there again. `#max=1500` at the end of the address: a post only when the price gets there.

| Shop | Example | What it had on 2026-12-25 | Notes |
|---|---|---|---|
| **Skąpiec** | https://www.skapiec.pl/site/cat/1/comp/932562482 | Ryzen 5 7500F: from 571.90 zł | ✅ the lowest price of all shops it knows; the best place for parts of a PC in Poland |
| Skąpiec | https://www.skapiec.pl/site/cat/13/comp/917148187 | ASUS TUF B650M-Plus WiFi: from 659.99 zł | ✅ |
| Morele | https://www.morele.net/dysk-ssd-lexar-nm790-2tb-m-2-2280-pci-e-x4-gen4-nvme-lnm790x002t-rnnng-12848184/ | Lexar NM790 2 TB: 1,743 zł | ✅ |
| ProLine | https://proline.pl/sapphire-radeon-rx-9060-xt-pulse-16gb-pci-e-gddr6-11350-03-20g-p8209861 | Sapphire RX 9060 XT 16 GB: 3,699 zł | ✅ |
| Sferis | https://www.sferis.pl/karta-graf-sapphire-pulse-rx-9060-xt-gaming-16gb-i579563 | the same card: 3,925.90 zł | ✅ |
| allkeyshop | https://www.allkeyshop.com/blog/buy-baldurs-gate-3-cd-key-compare-prices/ | Baldur's Gate 3: from €12.39 | ✅ the lowest price of the shops with keys; two hours later it was €12.77 |
| PlayStation Store | https://store.playstation.com/pl-pl/product/EP0700-PPSA04609_00-ELDENRING0000000 | Elden Ring: 168.35 zł | ✅ `pl-pl` in the address = prices in złoty |
| Xbox | https://www.xbox.com/pl-PL/games/store/elden-ring/9p3j32ctxlrz | Elden Ring: 194.35 zł | ✅ `pl-PL` = prices in złoty |
| GOG | https://www.gog.com/en/game/cyberpunk_2077 | Cyberpunk 2077: $17.99, −70% | ✅ the page says the price in dollars |
| Nintendo | https://www.nintendo.com/us/store/products/the-legend-of-zelda-tears-of-the-kingdom-switch/ | $69.99 | ✅ the American shop |
| IKEA | https://www.ikea.com/pl/pl/p/billy-regal-bialy-00263850/ | Billy: 279 zł | ✅ |
| Elgato | https://www.elgato.com/pl/pl/p/galleon-100-sd-stream-deck-integrated-mechanical-keyboard-ch-912a31i-na | 1,219.99 zł | ✅ |
| Tania Książka | https://www.taniaksiazka.pl/terraformacja-marsa-gra-kosciana-rebel-p-1886620.html | 111.93 zł, not available | ✅ good for "there again" |
| JSAUX (Shopify) | https://jsaux.com/products/steam-deck-docking-station | a dock for the Steam Deck: from $29.99 | ✅ every shop on Shopify works like this; `?variant=…` picks a variant |
| Instant Gaming, Eneba | https://www.instant-gaming.com/en/4804-buy-key-steam-baldurs-gate-iii/ | $53.49 | ✅ |

Prices of games on Steam, in your currency and with their history: [free-stuff.md](free-stuff.md) and [json-apis.md](json-apis.md).

**They let no programs in (403) or show them an empty page:** Allegro, Ceneo, x-kom, Media Expert, RTV Euro AGD, OleOle, Komputronik, Neonet, Empik, e-katalog.pl, idealo, Geizhals, PCPartPicker, gg.deals, Newegg, Kaufland, Botland, Kamami, TME. **They do, but without data about the price:** MediaMarkt, Humble Store.

## Lists: ads, flats, jobs

A post for each new thing, with the price, the place and the picture. Best with the newest first.

| Site | Address (the newest first where that is possible) | On a page | Notes |
|---|---|---|---|
| OLX | https://www.olx.pl/elektronika/gry-konsole/q-steam-deck/?search%5Border%5D=created_at:desc | 20 | ✅ every search and category; one town alone: `/elektronika/gry-konsole/tczew/q-steam-deck/` |
| Allegro Lokalnie | https://allegrolokalnie.pl/oferty/q/steam%20deck?sort=startingTime-desc | 60 | ✅ also `sort=price-asc` |
| Sprzedajemy.pl | https://sprzedajemy.pl/elektronika | 30 | ✅ |
| Gratka | https://gratka.pl/nieruchomosci/mieszkania/tczew?sort=newest | 35 | ✅ |
| Domiporta | https://www.domiporta.pl/mieszkanie/sprzedam/pomorskie/tczew?SortingOrderDirection=InsertionDateDescending | 36 | ✅ with the day it was added |
| Nieruchomości-online | https://www.nieruchomosci-online.pl/szukaj.html?3,mieszkanie,sprzedaz,,Tczew | 43 | ✅ |
| Morizon | https://www.morizon.pl/mieszkania/tczewski/miasto-tczew/ | 35 | ✅ `robots.txt` forbids the addresses sorted by the newest |
| Aplikuj.pl | https://www.aplikuj.pl/praca/tczew | 50 | ✅ only the names of the jobs |
| Morele, a shelf | https://www.morele.net/kategoria/dyski-ssd-518/ | 30 | ✅ with `#prices` also a post when a price changes |
| Apple, refurbished Macs | https://www.apple.com/pl/shop/refurbished/mac | 41 | ✅ |
| Datart (Czechia) | https://www.datart.cz/graficke-karty-amd-radeon-rx-9060-xt | 9 | ✅ in crowns |

**Without such data:** Otomoto, Adresowo.pl, Praca.pl, No Fluff Jobs, Just Join IT, RocketJobs, ProLine (shelves), Back Market. **403:** Pracuj.pl, GoWork, Jobs.pl, Bulldogjob, theprotocol.it, Otodom, Autoplac, Swappa, Printables.

## Events and films

| Site | Address | How many | Notes |
|---|---|---|---|
| eBilet | https://www.ebilet.pl/muzyka | 18 | ✅ with the day, the hour and the town |
| Eventbrite | https://www.eventbrite.com/d/poland--gda%C5%84sk/events/ | 17 | ✅ |
| Meetup | https://www.meetup.com/find/pl--gda%C5%84sk/ | 5 | ✅ |
| Rotten Tomatoes: in cinemas | https://www.rottentomatoes.com/browse/movies_in_theaters | 28 | ✅ |

Songkick has such data on the page of every town (50 concerts); its search gives the address. **Without data:** Filmweb, Helios, Cinema City, Bilety24, AllEvents. **403 or 429:** Biletyna.pl, KupBilecik, Ticketmaster, Bandsintown, Multikino, trojmiasto.pl.

## In one channel

```json
{
  "Parts for a PC": {
    "Webhook": "${DISCORD_WEBHOOK_PRICES}",
    "TimeChecker": 60,
    "RSS": [
      "https://www.skapiec.pl/site/cat/1/comp/932562482",
      "https://www.skapiec.pl/site/cat/13/comp/917148187",
      "https://proline.pl/sapphire-radeon-rx-9060-xt-pulse-16gb-pci-e-gddr6-11350-03-20g-p8209861",
      "https://www.morele.net/dysk-ssd-lexar-nm790-2tb-m-2-2280-pci-e-x4-gen4-nvme-lnm790x002t-rnnng-12848184/#max=1300"
    ],
    "Filters": { "Include": ["Price drop", "Available again"], "Fields": ["categories"] }
  }
}
```

The filter leaves only drops of a price and things that are there again. Once an hour is enough, and kind to the shop.
