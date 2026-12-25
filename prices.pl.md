# Ceny, ogłoszenia, mieszkania, praca, wydarzenia: strony bez feedu

[← Spis treści](README.pl.md) · [English](prices.md)

Sprawdzone **25.12.2026** zwykłym publicznym GET-em, bez kluczy i logowania; przed każdą stroną jej `robots.txt`. Te strony nie mają feedu, ale mówią wyszukiwarkom, co pokazują ([schema.org](https://schema.org/)), i XFeeder (gałąź `Beta`, `Settings.PageLists`) czyta właśnie to. Wystarczy adres w `RSS`; słowa po `#` opisuje [docs/prices.pl.md](https://github.com/yhymid/XFeeder/blob/Beta/docs/prices.pl.md).

## Cena jednej rzeczy

Post wychodzi, gdy cena się zmieni, gdy rzecz się wyprzeda i gdy znów jest. `#max=1500` na końcu adresu: post dopiero, gdy cena tam spadnie.

| Sklep | Przykład | Co było 25.12.2026 | Uwagi |
|---|---|---|---|
| **Skąpiec** | https://www.skapiec.pl/site/cat/1/comp/932562482 | Ryzen 5 7500F: od 571,90 zł | ✅ najniższa cena ze wszystkich sklepów, które zna; najlepsze miejsce na części do PC |
| Skąpiec | https://www.skapiec.pl/site/cat/13/comp/917148187 | ASUS TUF B650M-Plus WiFi: od 659,99 zł | ✅ |
| Morele | https://www.morele.net/dysk-ssd-lexar-nm790-2tb-m-2-2280-pci-e-x4-gen4-nvme-lnm790x002t-rnnng-12848184/ | Lexar NM790 2 TB: 1 743 zł | ✅ |
| ProLine | https://proline.pl/sapphire-radeon-rx-9060-xt-pulse-16gb-pci-e-gddr6-11350-03-20g-p8209861 | Sapphire RX 9060 XT 16 GB: 3 699 zł | ✅ |
| Sferis | https://www.sferis.pl/karta-graf-sapphire-pulse-rx-9060-xt-gaming-16gb-i579563 | ta sama karta: 3 925,90 zł | ✅ |
| allkeyshop | https://www.allkeyshop.com/blog/buy-baldurs-gate-3-cd-key-compare-prices/ | Baldur's Gate 3: od 12,39 € | ✅ najniższa cena w sklepach z kluczami; po dwóch godzinach było już 12,77 € |
| PlayStation Store | https://store.playstation.com/pl-pl/product/EP0700-PPSA04609_00-ELDENRING0000000 | Elden Ring: 168,35 zł | ✅ `pl-pl` w adresie = ceny w złotych |
| Xbox | https://www.xbox.com/pl-PL/games/store/elden-ring/9p3j32ctxlrz | Elden Ring: 194,35 zł | ✅ `pl-PL` = ceny w złotych |
| GOG | https://www.gog.com/en/game/cyberpunk_2077 | Cyberpunk 2077: 17,99 $, −70% | ✅ strona podaje cenę w dolarach |
| Nintendo | https://www.nintendo.com/us/store/products/the-legend-of-zelda-tears-of-the-kingdom-switch/ | 69,99 $ | ✅ sklep amerykański |
| IKEA | https://www.ikea.com/pl/pl/p/billy-regal-bialy-00263850/ | Billy: 279 zł | ✅ |
| Elgato | https://www.elgato.com/pl/pl/p/galleon-100-sd-stream-deck-integrated-mechanical-keyboard-ch-912a31i-na | 1 219,99 zł | ✅ |
| Tania Książka | https://www.taniaksiazka.pl/terraformacja-marsa-gra-kosciana-rebel-p-1886620.html | 111,93 zł, niedostępne | ✅ dobre na „znów jest” |
| JSAUX (Shopify) | https://jsaux.com/products/steam-deck-docking-station | stacja do Steam Decka: od 29,99 $ | ✅ tak samo każdy sklep na Shopify; `?variant=…` wybiera wariant |
| Instant Gaming, Eneba | https://www.instant-gaming.com/en/4804-buy-key-steam-baldurs-gate-iii/ | 53,49 $ | ✅ |

Ceny gier na Steamie, w złotych i z historią: [free-stuff.pl.md](free-stuff.pl.md) i [json-apis.pl.md](json-apis.pl.md).

**Nie wpuszczają programów (403) albo pokazują im pustą stronę:** Allegro, Ceneo, x-kom, Media Expert, RTV Euro AGD, OleOle, Komputronik, Neonet, Empik, e-katalog.pl, idealo, Geizhals, PCPartPicker, gg.deals, Newegg, Kaufland, Botland, Kamami, TME. **Wpuszczają, ale bez danych o cenie:** MediaMarkt, Humble Store.

## Listy: ogłoszenia, mieszkania, praca

Post o każdej nowej rzeczy, z ceną, miejscem i zdjęciem. Najlepiej lista od najnowszych.

| Strona | Adres (od najnowszych, gdzie się da) | Ile na stronie | Uwagi |
|---|---|---|---|
| OLX | https://www.olx.pl/elektronika/gry-konsole/q-steam-deck/?search%5Border%5D=created_at:desc | 20 | ✅ każde wyszukiwanie i kategoria; samo miasto: `/elektronika/gry-konsole/tczew/q-steam-deck/` |
| Allegro Lokalnie | https://allegrolokalnie.pl/oferty/q/steam%20deck?sort=startingTime-desc | 60 | ✅ także `sort=price-asc` |
| Sprzedajemy.pl | https://sprzedajemy.pl/elektronika | 30 | ✅ |
| Gratka | https://gratka.pl/nieruchomosci/mieszkania/tczew?sort=newest | 35 | ✅ |
| Domiporta | https://www.domiporta.pl/mieszkanie/sprzedam/pomorskie/tczew?SortingOrderDirection=InsertionDateDescending | 36 | ✅ z dniem dodania |
| Nieruchomości-online | https://www.nieruchomosci-online.pl/szukaj.html?3,mieszkanie,sprzedaz,,Tczew | 43 | ✅ |
| Morizon | https://www.morizon.pl/mieszkania/tczewski/miasto-tczew/ | 35 | ✅ adresów od najnowszych zabrania `robots.txt` |
| Aplikuj.pl | https://www.aplikuj.pl/praca/tczew | 50 | ✅ same nazwy stanowisk |
| Morele, półka | https://www.morele.net/kategoria/dyski-ssd-518/ | 30 | ✅ z `#prices` post także przy zmianie ceny |
| Apple, odnowione Maki | https://www.apple.com/pl/shop/refurbished/mac | 41 | ✅ |
| Datart (Czechy) | https://www.datart.cz/graficke-karty-amd-radeon-rx-9060-xt | 9 | ✅ w koronach |

**Bez takich danych:** Otomoto, Adresowo.pl, Praca.pl, No Fluff Jobs, Just Join IT, RocketJobs, ProLine (półki), Back Market. **403:** Pracuj.pl, GoWork, Jobs.pl, Bulldogjob, theprotocol.it, Otodom, Autoplac, Swappa, Printables.

## Wydarzenia i filmy

| Strona | Adres | Ile | Uwagi |
|---|---|---|---|
| eBilet | https://www.ebilet.pl/muzyka | 18 | ✅ z dniem, godziną i miastem |
| Eventbrite | https://www.eventbrite.com/d/poland--gda%C5%84sk/events/ | 17 | ✅ |
| Meetup | https://www.meetup.com/find/pl--gda%C5%84sk/ | 5 | ✅ |
| Rotten Tomatoes: w kinach | https://www.rottentomatoes.com/browse/movies_in_theaters | 28 | ✅ |

Songkick ma takie dane na stronie każdego miasta (50 koncertów); jej adres bierze się z wyszukiwarki Songkicka. **Bez danych:** Filmweb, Helios, Cinema City, Bilety24, AllEvents. **403 albo 429:** Biletyna.pl, KupBilecik, Ticketmaster, Bandsintown, Multikino, trojmiasto.pl.

## W jednym kanale

```json
{
  "Części do PC": {
    "Webhook": "${DISCORD_WEBHOOK_CENY}",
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

Filtr zostawia tylko obniżki i powroty do sprzedaży. Raz na godzinę wystarcza i nie męczy sklepu.
