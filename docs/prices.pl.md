# Ceny, ogłoszenia, mieszkania, wydarzenia: strony bez feedu

*[English version](prices.md)*

Wiele stron bez feedu mówi to, co pokazuje, drugi raz: jako dane dla wyszukiwarek
([schema.org](https://schema.org/) w `<script type="application/ld+json">`). XFeeder czyta te dane
(`src/page_list.rs`, `src/price.rs`), więc wystarczy adres strony. Adresy poniżej sprawdzono 2026-12-25.

## Cena jednej rzeczy

Wpisz stronę produktu w `RSS`. Pierwsze sprawdzenie tylko zapisuje cenę. Potem post wychodzi, gdy cena
się zmieni, gdy rzecz się wyprzeda i gdy znów jest dostępna:

> 📉 **Lexar NM790 2TB: 1 599 zł**
> **Było:** 1 743 zł (−8%)
> Najniższa cena od 3.11.2026

Serwery niektórych sklepów nie zgadzają się co do ceny, a inne sklepy próbują kilku. Cena, która
wyszła w ciągu ostatniej doby, wychodzi drugi raz dopiero, gdy utrzyma się sześć godzin; „wyprzedane"
i „znów dostępne" wychodzą dwa razy na dobę, a potem dopiero, gdy trwa to godzinę.

| Sklep | Adres |
|---|---|
| Skąpiec: najniższa cena ze wszystkich sklepów, które zna | `https://www.skapiec.pl/site/cat/1/comp/932562482` |
| allkeyshop: najniższa cena w sklepach z kluczami do gier | `https://www.allkeyshop.com/blog/buy-baldurs-gate-3-cd-key-compare-prices/` |
| Morele, ProLine, Sferis | `https://www.morele.net/dysk-ssd-lexar-nm790-2tb-m-2-2280-pci-e-x4-gen4-nvme-lnm790x002t-rnnng-12848184/`, `https://proline.pl/sapphire-radeon-rx-9060-xt-pulse-16gb-pci-e-gddr6-11350-03-20g-p8209861`, `https://www.sferis.pl/karta-graf-sapphire-pulse-rx-9060-xt-gaming-16gb-i579563` |
| Xbox | `https://www.xbox.com/pl-PL/games/store/elden-ring/9p3j32ctxlrz` |
| PlayStation Store | strona gry pod `https://store.playstation.com/pl-pl/` |
| GOG | `https://www.gog.com/en/game/cyberpunk_2077` |
| Nintendo | produkt pod `https://www.nintendo.com/us/store/products/` |
| IKEA | `https://www.ikea.com/pl/pl/p/billy-regal-bialy-00263850/` |
| Sklepy na Shopify | `https://jsaux.com/products/steam-deck-docking-station`; `?variant=…` w adresie wybiera jeden wariant |

Gry na Steamie mają [własne źródła](configuration.pl.md), z ceną w Twojej walucie.

## Listy: ogłoszenia, mieszkania, półki sklepu, wydarzenia

Wpisz stronę z listą w `RSS`, najlepiej posortowaną od najnowszych. Wychodzi to, co na niej nowe,
z ceną, miejscem, stanem i zdjęciem:

| Co | Adres |
|---|---|
| OLX | `https://www.olx.pl/elektronika/gry-konsole/q-steam-deck/?search%5Border%5D=created_at:desc` |
| Allegro Lokalnie | `https://allegrolokalnie.pl/oferty/q/steam%20deck?sort=startingTime-desc` |
| Sprzedajemy.pl | `https://sprzedajemy.pl/elektronika` |
| Mieszkania: Gratka, Domiporta, Nieruchomości-online, Morizon | `https://gratka.pl/nieruchomosci/mieszkania/krakow?sort=newest`, `https://www.domiporta.pl/mieszkanie/sprzedam/malopolskie/krakow?SortingOrderDirection=InsertionDateDescending`, `https://www.nieruchomosci-online.pl/szukaj.html?3,mieszkanie,sprzedaz,,Kraków`, `https://www.morizon.pl/mieszkania/krakow/` |
| Praca: Aplikuj.pl | `https://www.aplikuj.pl/praca/krakow` |
| Półka sklepu: Morele, odnowione Maki od Apple | `https://www.morele.net/kategoria/dyski-ssd-518/`, `https://www.apple.com/pl/shop/refurbished/mac` |
| Wydarzenia, z dniem i miejscem | `https://www.ebilet.pl/muzyka`, `https://www.eventbrite.com/d/poland--gda%C5%84sk/events/`, `https://www.meetup.com/find/pl--gda%C5%84sk/`; strona miasta na Songkicku |
| Filmy w kinach | `https://www.rottentomatoes.com/browse/movies_in_theaters` |

Ogłoszenie, które pojawia się na końcu długiej strony, nie wychodzi: inne się sprzedały, a to
przesunęło się z następnej strony.

## Słowa po `#`

Stoją na końcu adresu, oddzielone przecinkami, i zostają w XFeederze: strona ich nie widzi.

| Słowo | Co robi |
|---|---|
| `#max=1500` | Tylko to, co kosztuje najwyżej 1500. Przy stronie jednej rzeczy: post, gdy cena tam spadnie. |
| `#min=200` | Tylko to, co kosztuje co najmniej 200. |
| `#step=5` | Tylko zmiany o co najmniej 5 %, licząc od ceny z ostatniego posta. Bez tego 1 %: sklepy z kluczami zmieniają swoje o grosze przez cały dzień. `#step=0`: każda zmiana. |
| `#prices` | Rzecz z listy wychodzi jeszcze raz, gdy zmieni się jej cena. |
| `#list` | Lista ze strony, która jest o jednej rzeczy. |
| `#links` | Linki strony z aktualnościami, a nie jej dane ([pages.pl.md](pages.pl.md)). |

`https://www.olx.pl/…/q-steam-deck/?search%5Border%5D=created_at:desc#max=1500,min=500`

Z którymkolwiek z tych słów czytana jest sama strona, także wtedy, gdy podaje feed; bez nich
pierwszeństwo ma jej feed, jak dotąd.

## W kanale

```json
{
  "Ceny": {
    "Webhook": "${DISCORD_WEBHOOK_CENY}",
    "TimeChecker": 60,
    "RSS": [
      "https://www.skapiec.pl/site/cat/1/comp/932562482",
      "https://www.gog.com/en/game/cyberpunk_2077"
    ],
    "Filters": { "Include": ["Price drop", "Available again"], "Fields": ["categories"] }
  }
}
```

Kategorie takich postów to `Price drop` (taniej), `Price rise` (drożej), `Lowest price` (taniej
jeszcze nie było, odkąd XFeeder patrzy na tę cenę; od drugiego dnia), `Sold out` (wyprzedane)
i `Available again` (znów jest); kategorie listy to słowa strony (`Offer`, `Product`, `Event`). Samo
`"Include": ["Lowest price"]` to najcichszy kanał z cenami. Raz na godzinę wystarcza dla cen i nie
męczy sklepu.

## Które strony da się czytać

Pokazuje to `xfeeder preview ADRES`. Nie wszystkie mają takie dane, a niektóre nie wpuszczają żadnych
programów: z 51 list, które odpowiedziały, miało je 16, a ze sklepów 16 z 22. Dla pozostałych są
[`HtmlLists`](configuration.pl.md) z selektorami strony. `Settings.PageLists: false` wyłącza to wszystko.
