# APIs without a feed

[← Index](README.md) · [Polski](json-apis.pl.md)

Sites that answer programs with JSON and have no feed. Checked **2026-12-25** with plain public GET requests, no key and no login; what each site says about programs was read first.

XFeeder reads them since Beta 45395ea with `Settings.JsonLists` ([how to write one](https://github.com/yhymid/XFeeder/blob/Beta/docs/json-lists.md)): the settings below say where title, link and the rest are.

| What | Address | How often it changes | Limits |
|---|---|---|---|
| Launches into space | https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10 | a few a day; one that is put off comes again | 15 questions an hour without a key |
| GOG: prices of games with a word in the name | https://catalog.gog.com/v1/catalog?limit=20&query=like:witcher&countryCode=PL&locale=en-US&currencyCode=PLN&order=desc:score | when a price changes | none given |
| Hacker News: stories with a word in them | https://hn.algolia.com/api/v1/search_by_date?tags=story&query=rust&hitsPerPage=20 | by the word | none given; no robots.txt |
| The euro at the Polish central bank | https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json | each working day at noon | none given |
| Gold at the Polish central bank | https://api.nbp.pl/api/cenyzlota/last/5/?format=json | each working day | none given |
| The air at a station in Poland (729: Gdańsk) | https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729 | when the air gets better or worse | none given |

```json
{
  "Settings": {
    "JsonLists": {
      "https://ll.thespacedevs.com/2.3.0/launches/upcoming/": {
        "items": "results",
        "title": "{name}",
        "text": "{mission.description}<br>**From:** {pad.name}, {pad.location.name}<br>**Status:** {status.name}",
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
        "text": "{developers}, {genres.name}<br>**Without the discount:** {price.base}",
        "image": "coverHorizontal",
        "link": "https://www.gog.com/en/game/{slug}",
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
        "text": "{story_text}<br><a href=\"https://news.ycombinator.com/item?id={objectID}\">Comments ({num_comments})</a>",
        "date": "created_at",
        "author": "author",
        "id": "objectID"
      },
      "https://api.nbp.pl/api/exchangerates/rates/a/eur/": {
        "items": "rates",
        "title": "Euro: {mid} zł",
        "text": "Table {no}",
        "date": "effectiveDate",
        "id": "no"
      },
      "https://api.nbp.pl/api/cenyzlota/": {
        "title": "Gold: {cena} zł/g",
        "date": "data",
        "id": "data"
      },
      "https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729": {
        "title": "Air in Gdańsk: {AqIndex.Nazwa kategorii indeksu}",
        "id": "{AqIndex.Identyfikator stacji pomiarowej}",
        "watch": "{AqIndex.Nazwa kategorii indeksu}"
      }
    }
  }
}
```

- **GOG's catalog** takes the filters of the shop's own page: `query=like:…`, `discounted=eq:true`, `price=between:0,20`, `genres=in:rpg`, `order=desc:trending`, `order=desc:storeReleaseDate`. Titles and genres come in the language of `locale`, prices in `currencyCode`.
- **The air**: the numbers of the stations are in `https://api.gios.gov.pl/pjp-api/v1/rest/station/findAll?page=0&size=300` (Tczew 20607, Gdańsk 729, 731, 736).
- XFeeder reads some APIs by itself, when they call things by the usual names. Try `xfeeder preview <address>` first.

## Left out

| Site | Why (2026-12-25) |
|---|---|
| CheapShark, FreeToGame | their robots.txt keeps programs out of `/api/`, though both have a page on how to use it |
| Fanatical | "Request blocked" |
