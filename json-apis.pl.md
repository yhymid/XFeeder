# API bez feedu

[← Spis](README.pl.md) · [English](json-apis.md)

Strony, które odpowiadają programom JSON-em, a feedu nie mają. Sprawdzone **2026-12-25** zwykłymi publicznymi zapytaniami GET, bez klucza i bez logowania; najpierw przeczytane zostało, co każda mówi o programach.

XFeeder czyta je od Beta 45395ea dzięki `Settings.JsonLists` ([jak to napisać](https://github.com/yhymid/XFeeder/blob/Beta/docs/json-lists.pl.md)): ustawienia poniżej mówią, gdzie jest tytuł, link i reszta.

| Co | Adres | Jak często się zmienia | Limity |
|---|---|---|---|
| Starty rakiet | https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10 | kilka dziennie; przełożony przychodzi znowu | 15 zapytań na godzinę bez klucza |
| GOG: ceny gier ze słowem w nazwie | https://catalog.gog.com/v1/catalog?limit=20&query=like:witcher&countryCode=PL&locale=pl-PL&currencyCode=PLN&order=desc:score | gdy zmieni się cena | nie podano |
| Hacker News: historie ze słowem w środku | https://hn.algolia.com/api/v1/search_by_date?tags=story&query=rust&hitsPerPage=20 | zależnie od słowa | nie podano; brak robots.txt |
| Euro w NBP | https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json | w każdy dzień roboczy w południe | nie podano |
| Złoto w NBP | https://api.nbp.pl/api/cenyzlota/last/5/?format=json | w każdy dzień roboczy | nie podano |
| Powietrze na stacji (729: Gdańsk) | https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729 | gdy zrobi się lepsze albo gorsze | nie podano |

```json
{
  "Settings": {
    "JsonLists": {
      "https://ll.thespacedevs.com/2.3.0/launches/upcoming/": {
        "items": "results",
        "title": "{name}",
        "text": "{mission.description}<br>**Skąd:** {pad.name}, {pad.location.name}<br>**Stan:** {status.name}",
        "image": "image.image_url",
        "author": "launch_service_provider.name",
        "link": "https://spacelaunchnow.me/launch/{slug}",
        "date": "last_updated",
        "starts": "net",
        "id": "id",
        "watch": "net"
      },
      "https://catalog.gog.com/v1/catalog": {
        "items": "products",
        "title": "{title}: {price.final}",
        "text": "{developers}, {genres.name}<br>**Bez zniżki:** {price.base}",
        "image": "coverHorizontal",
        "link": "https://www.gog.com/pl/game/{slug}",
        "id": "id",
        "watch": "price.final"
      },
      "https://hn.algolia.com/api/v1/search_by_date": {
        "items": "hits",
        "title": "title",
        "link": [
          "url",
          "https://news.ycombinator.com/item?id={objectID}"
        ],
        "text": "{story_text}<br><a href=\"https://news.ycombinator.com/item?id={objectID}\">Komentarze ({num_comments})</a>",
        "date": "created_at",
        "author": "author",
        "id": "objectID"
      },
      "https://api.nbp.pl/api/exchangerates/rates/a/eur/": {
        "items": "rates",
        "title": "Euro: {mid} zł",
        "text": "Tabela {no}",
        "date": "effectiveDate",
        "id": "no"
      },
      "https://api.nbp.pl/api/cenyzlota/": {
        "title": "Złoto: {cena} zł/g",
        "date": "data",
        "id": "data"
      },
      "https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729": {
        "title": "Powietrze w Gdańsku: {AqIndex.Nazwa kategorii indeksu}",
        "id": "{AqIndex.Identyfikator stacji pomiarowej}",
        "watch": "{AqIndex.Nazwa kategorii indeksu}"
      }
    }
  }
}
```

- **Katalog GOG** przyjmuje filtry strony sklepu: `query=like:…`, `discounted=eq:true`, `price=between:0,20`, `genres=in:rpg`, `order=desc:trending`, `order=desc:storeReleaseDate`. Tytuły i gatunki są w języku z `locale`, ceny w `currencyCode`.
- **Powietrze**: numery stacji są w `https://api.gios.gov.pl/pjp-api/v1/rest/station/findAll?page=0&size=300` (Tczew 20607, Gdańsk 729, 731, 736).
- Część API XFeeder czyta sam, gdy wszystko nazywa się w nich tak jak zwykle. Najpierw spróbuj `xfeeder preview <adres>`.

## Pominięte

| Strona | Dlaczego (2026-12-25) |
|---|---|
| CheapShark, FreeToGame | ich robots.txt nie wpuszcza programów do `/api/`, choć obie mają stronę o tym, jak go używać |
| Fanatical | „Request blocked” |
