# Newsy o grach, przeceny i pakiety

[← Spis](../README.pl.md) · [English](games-deals.md)

Newsy o grach, pakiety i przeceny. Darmowe gry samych sklepów (Epic, Steam, GOG, Game Pass) są w [free-stuff.pl.md](../free-stuff.pl.md), opisy zmian w [games/](../games/steam.pl.md).

Inne strony tego działu: [Polskie strony](polish.pl.md) · [Technologia](tech.pl.md) · [Programowanie](programming.pl.md) · [Nauka i ciekawostki](curiosities.pl.md) · [YouTube](youtube.pl.md) · [Czas wolny](leisure.pl.md).

Sprawdzone **23.12.2026** wersją Beta 9dd0a9d: 19 feedów, po dwa wpisy z każdego przeszły całą drogę do gotowego posta (wysłanego do atrapy Discorda). **1.01.2027** doszedł jeszcze jeden, obejrzany jako post wersji Beta f0459bc.

- ⭐: od tych warto zacząć.
- **Wpisy**: jak często strona pisała przez ostatnie cztery tygodnie (albo przez czas, który obejmuje jej feed).
- **Kanał**: ustawienia kanału, z którymi posty są całe. `FullText` bierze tekst ze strony artykułu, gdy feed ma sam tytuł, jedno zdanie albo początek artykułu („[…]”), a `OgImage` jej obrazek. Oba nie ruszają wpisów, które mają własne, więc można je włączyć dla całego kanału.
- Feed działa w XFeederze bez niczego więcej, chyba że uwaga pod tabelami mówi inaczej.

## Newsy o grach

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | Digital Foundry | https://www.digitalfoundry.net/feeds/latest | 2 dziennie | — | Jak gry działają i wyglądają, z pomiarami |
| ⭐ | Rock Paper Shotgun | https://www.rockpapershotgun.com/feed | 7 dziennie | — | Gry na PC, z charakterem |
| ⭐ | Time Extension | https://www.timeextension.com/feeds/latest | 7 dziennie | — | Retro i historia gier |
| ⭐ | Game File | https://www.gamefile.news/feed | 3 w tygodniu | — | Branża okiem doświadczonego reportera (część płatna) |
| ⭐ | Read Only Memo | https://readonlymemo.com/rss/ | 2 w miesiącu | — | Emulacja: ludzie, dzięki którym stare gry żyją, pisze Wes Fenlon |
|  | Aftermath | https://aftermath.site/rss/ | 2 dziennie | — | Gry i praca, od niezależnych dziennikarzy |
|  | PC Gamer | https://www.pcgamer.com/rss/ | 18 dziennie | — | Newsy i poradniki, dużo wpisów |
|  | Eurogamer | https://www.eurogamer.net/feed | 7 dziennie | `FullText` | Newsy, recenzje |
|  | Ars Technica: gry | https://feeds.arstechnica.com/arstechnica/gaming | 2 w tygodniu | — | Mało wpisów, długie teksty |

## Pakiety i przeceny gier

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | Indie Game Bundles | https://www.indiegamebundles.com/feed/ | 2 dziennie | `FullText`, `OgImage` | Każdy nowy pakiet i większość rozdawnictw |
| ⭐ | GG.deals: newsy | https://gg.deals/news/feed/ | 19 dziennie | — | Darmowe gry, pakiety, promocje; historia cen na stronie |
| ⭐ | Humble Bundle: wszystkie pakiety | https://www.humblebundle.com/bundles | 1 dziennie | — | Gry, książki i programy (57 dnia 2026-12-25), prosto ze sklepu; to strona, patrz niżej |
|  | HotUKDeals: gry | https://www.hotukdeals.com/rss/tag/gaming | 250 dziennie | `FullText` | Gry i sprzęt w brytyjskich sklepach |
|  | Pepper: gry | https://www.pepper.pl/rss/grupa/gry | 70 dziennie | `FullText` | Ta sama społeczność w Polsce |
|  | Pepper: Steam | https://www.pepper.pl/rss/grupa/steam | 18 dziennie | `FullText` | Tylko to, co na Steam |

**Humble Bundle** nie ma feedu, ale jego strona z pakietami to lista kart, którą czyta `Settings.HtmlLists` (oglądana 2026-12-25, 918 KB; jej robots.txt na to pozwala):

```json
{ "Settings": { "HtmlLists": {
    "https://www.humblebundle.com/bundles": {
      "itemSelector": "[data-testid='product-card']",
      "titleSelector": "[data-testid='product-card-footer'] a[data-testid='product-link']",
      "linkSelector": "a[data-testid='product-link']",
      "imageSelector": "[data-testid='product-thumbnail'] img",
      "contentSelector": "[data-testid='bundle-hover']"
    }
} } }
```

Post ma nazwę, zawartość pakietu, liczbę rzeczy i ich wartość. Karty nie mają daty, więc datą posta jest czas sprawdzenia.

## Okazje na wszystko

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | Pepper: gorące (PL) | https://www.pepper.pl/rss/gor%C4%85ce | 180 dziennie | `FullText` | Polska |
|  | mydealz: gorące (DE) | https://www.mydealz.de/rss/trending | 220 dziennie | `FullText` | Niemcy |
|  | HotUKDeals: gorące (UK) | https://www.hotukdeals.com/rss/trending | 210 dziennie | `FullText` | Wielka Brytania |
|  | Dealabs: gorące (FR) | https://www.dealabs.com/rss/tendance | 190 dziennie | `FullText` | Francja |
|  | Slickdeals: strona główna (US) | https://slickdeals.net/newsearch.php?mode=frontpage&searcharea=deals&searchin=first&rss=1 | 140 dziennie | — | Stany Zjednoczone |
|  | 9to5Toys (US) | https://9to5toys.com/feed/ | 30 dziennie | — | Elektronika i Apple, dużo wpisów |

## Tylko naprawdę gorące okazje

Pepper, mydealz, HotUKDeals i Dealabs działają na tym samym oprogramowaniu: `/rss/hot` ma od 180 do 220 okazji dziennie z temperaturą w tytule, a filtr zostawia najlepsze. Okazja poniżej progu nie przepada: przyjdzie, gdy tyle uzbiera, o ile jest jeszcze wśród ostatnich 30 w feedzie (dwie-trzy godziny; stąd `TimeChecker` 10).

```json
{ "RSS": ["https://www.pepper.pl/rss/gor%C4%85ce"], "TimeChecker": 10,
  "Filters": { "Include": ["/^(?:[4-9]\\d\\d|\\d{4,})°/"], "Fields": ["title"] },
  "FullText": true }
```

**Cała okazja w poście** (Beta od 25.12.2026): z `FullText` XFeeder czyta stronę każdej okazji. Feed urywa się po 130 znakach; post ma wtedy cały tekst, kod, cenę z następną najlepszą i rabatem względem niej, termin i koszt dostawy. Jedna strona na każdą okazję, która trafia do posta.

Najwyższe temperatury w jednej chwili 22.12.2026: Pepper 489°, mydealz 385°, Dealabs 363°, HotUKDeals 195°, więc każdy potrzebuje własnego progu.

## Uwagi

- Darmowe gry prosto ze sklepów, bez portali: [free-stuff.pl.md](../free-stuff.pl.md).
- **GG.deals**: feed jest otwarty, strony proszą o potwierdzenie, że nie jest się robotem, więc `FullText` nic tam nie dostanie.
- Linki Slickdeals i 9to5Toys prowadzą przez licznik strony; XFeeder ich nie zmienia.

## Gotowe do wklejenia: te z ⭐

Adresy webhooków idą do `.env`; kanał, którego nie chcesz, po prostu usuń.

```json
{
  "channels": {
    "game-news": {
      "Webhook": "${DISCORD_WEBHOOK_GAME_NEWS}",
      "RSS": [
        "https://www.digitalfoundry.net/feeds/latest",
        "https://www.rockpapershotgun.com/feed",
        "https://www.timeextension.com/feeds/latest",
        "https://www.gamefile.news/feed",
        "https://readonlymemo.com/rss/"
      ]
    },
    "bundles": {
      "Webhook": "${DISCORD_WEBHOOK_BUNDLES}",
      "RSS": [
        "https://www.indiegamebundles.com/feed/",
        "https://gg.deals/news/feed/"
      ],
      "FullText": true,
      "OgImage": true
    },
    "deals-hot": {
      "Webhook": "${DISCORD_WEBHOOK_DEALS}",
      "RSS": [
        "https://www.pepper.pl/rss/gor%C4%85ce"
      ],
      "TimeChecker": 10,
      "Filters": {
        "Include": [
          "/^(?:[4-9]\\d\\d|\\d{4,})°/"
        ],
        "Fields": [
          "title"
        ]
      },
      "FullText": true
    }
  }
}
```

Ile to wpisów: Newsy o grach: około 17 dziennie, Pakiety i przeceny gier: około 20 dziennie.

## Sprawdzone i pominięte

| Strona | Powód (23.12.2026) |
|---|---|
| itch.io (sales, featured) | wyzwanie (403) z maszyny w chmurze |
| Humble Bundle blog | bez nowych wpisów od sierpnia; pakiety są na stronie sklepu (wyżej) |
| Fanatical, camelcamelcamel | brak feedu, 403; API Fanatical blokuje programy (2026-12-25) |
| r/GameDeals | Reddit bez logowania nie daje feedów |
