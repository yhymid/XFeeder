# API bez feedu

[← Spis](README.pl.md) · [English](json-apis.md)

Strony, które odpowiadają programom JSON-em, a feedu nie mają. Sprawdzone **2026-12-25** zwykłymi publicznymi zapytaniami GET, bez klucza i bez logowania; najpierw przeczytane zostało, co każda mówi o programach.

Pierwszą tabelę XFeeder czyta od Beta d446f70 bez żadnych ustawień: wpisz adres w `RSS`.

| Co | Adres | Jak często przychodzi post | Limity |
|---|---|---|---|
| ProtonDB: jak gra działa na Linuksie i Steam Decku | https://www.protondb.com/app/1245620 | gdy zmieni się ocena | nie podano; odpowiada `304` |
| Are We Anti-Cheat Yet: 1167 gier z anti-cheatem i to, czy działają na Linuksie | https://areweanticheatyet.com/ | gdy gra dostanie inny stan: 7 w ostatnich dwunastu miesiącach | lista to plik na GitHubie, 59 KB |
| Hacker News: nowe historie ze słowem w środku | https://hn.algolia.com/?query=rust | zależnie od słowa | nie podano; brak robots.txt |
| Starty rakiet (The Space Devs) | https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10 | kilka dziennie; przełożony przychodzi znowu | 15 zapytań na godzinę bez klucza |
| Euro w NBP | https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json | w każdy dzień roboczy w południe | nie podano |
| Złoto w NBP | https://api.nbp.pl/api/cenyzlota/last/5/?format=json | w każdy dzień roboczy | nie podano |
| Powietrze na stacji (729: Gdańsk) | https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729 | gdy zrobi się lepsze albo gorsze | nie podano |

- **ProtonDB** ma osobną stronę dla każdej gry: numer jest ten sam co na Steamie. ELDEN RING `1245620`, The Witcher 3 `292030`, GTA V `271590`, Cyberpunk 2077 `1091500`, PUBG `578080`, Counter-Strike 2 `730`, Apex Legends `1172470`, Rainbow Six Siege `359550`, Rust `252490`, Call of Duty `1938090`.
- **Powietrze**: numery stacji są w `https://api.gios.gov.pl/pjp-api/v1/rest/station/findAll?page=0&size=300` (Gdańsk 729, 731, 736).
- **NBP**: `usd`, `gbp`, `chf`, `czk`, … zamiast `eur`.

## Z ustawieniem

Każde inne API potrzebuje kilku linii w `Settings.JsonLists` ([jak je napisać](https://github.com/yhymid/XFeeder/blob/Beta/docs/json-lists.pl.md)). Ceny gier na GOG, post przy każdej zmianie:

| Co | Adres |
|---|---|
| GOG: gry ze słowem w nazwie | https://catalog.gog.com/v1/catalog?limit=20&query=like:witcher&countryCode=PL&locale=pl-PL&currencyCode=PLN&order=desc:score |

```json
{
  "Settings": {
    "JsonLists": {
      "https://catalog.gog.com/v1/catalog": {
        "items": "products",
        "title": "{title}: {price.final}",
        "text": "{developers}, {genres.name}<br>**Bez zniżki:** {price.base}",
        "image": "coverHorizontal",
        "link": "https://www.gog.com/pl/game/{slug}",
        "id": "id",
        "watch": "price.final"
      }
    }
  }
}
```

- **Katalog GOG** przyjmuje filtry strony sklepu: `query=like:…`, `discounted=eq:true`, `price=between:0,20`, `genres=in:rpg`, `order=desc:trending`, `order=desc:storeReleaseDate`. Tytuły i gatunki są w języku z `locale`, ceny w `currencyCode`.
**Nowe ustawy**, tak jak ogłasza je Sejm (sprawdzone 1.01.2027; bez klucza, `robots.txt` na to pozwala):

| Co | Adres |
|---|---|
| Ustawy, od najnowszej | https://api.sejm.gov.pl/eli/acts/search?publisher=DU&type=Ustawa&limit=20&sortBy=promulgation&sortDir=desc |
| Wszystkie akty z Dziennika Ustaw, także rozporządzenia: kilka dziennie | ten sam bez `type=Ustawa&` |

```json
{
  "Settings": {
    "JsonLists": {
      "https://api.sejm.gov.pl/eli/acts/search": {
        "items": "items",
        "title": "title",
        "text": "**{displayAddress}** · {status}<br>**W życie od:** {entryIntoForce}<br>**Wydał:** {releasedBy}",
        "link": "https://isap.sejm.gov.pl/isap.nsf/DocDetails.xsp?id={address}",
        "id": "address",
        "date": "promulgation",
        "categories": "keywords"
      }
    }
  }
}
```

- **Ustawy**: kategorie posta to hasła nadane przez Sejm, więc `"Filters": { "Include": ["podat", "zasiłek"] }` zostawia to, co dotyczy podatków i zasiłków. Strona pod „Otwórz” ma tekst jako PDF; sprawdza, czy czyta ją człowiek, więc `FullText` nic tu nie doda.
- Część API XFeeder czyta sam, gdy wszystko nazywa się w nich tak jak zwykle. Najpierw spróbuj `xfeeder preview <adres>`.

## Pominięte

| Strona | Dlaczego (2026-12-25) |
|---|---|
| CheapShark, FreeToGame | ich robots.txt nie wpuszcza programów do `/api/`, choć obie mają stronę o tym, jak go używać |
| Fanatical | „Request blocked” |
