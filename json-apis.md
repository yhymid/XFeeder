# APIs without a feed

[← Index](README.md) · [Polski](json-apis.pl.md)

Sites that answer programs with JSON and have no feed. Checked **2026-12-25** with plain public GET requests, no key and no login; what each site says about programs was read first.

XFeeder reads the first table since Beta d446f70 without any setting: put the address in `RSS`.

| What | Address | How often there is a post | Limits |
|---|---|---|---|
| ProtonDB: how well a game runs on Linux and the Steam Deck | https://www.protondb.com/app/1245620 | when the rating changes | none given; answers `304` |
| Are We Anti-Cheat Yet: 1,167 games with an anti-cheat, and whether they run on Linux | https://areweanticheatyet.com/ | when a game gets another state: 7 in the last twelve months | the list is a file on GitHub, 59 KB |
| Hacker News: new stories with a word in them | https://hn.algolia.com/?query=rust | by the word | none given; no robots.txt |
| Launches into space (The Space Devs) | https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10 | a few a day; one that is put off comes again | 15 questions an hour without a key |
| The euro at the Polish central bank (NBP) | https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json | each working day at noon | none given |
| Gold at the Polish central bank (NBP) | https://api.nbp.pl/api/cenyzlota/last/5/?format=json | each working day | none given |
| The air at a station in Poland (729: Gdańsk) | https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729 | when it gets better or worse | none given |

- **ProtonDB** has one page for each game: the number is Steam's. ELDEN RING `1245620`, The Witcher 3 `292030`, GTA V `271590`, Cyberpunk 2077 `1091500`, PUBG `578080`, Counter-Strike 2 `730`, Apex Legends `1172470`, Rainbow Six Siege `359550`, Rust `252490`, Call of Duty `1938090`.
- **The air**: the numbers of the stations are in `https://api.gios.gov.pl/pjp-api/v1/rest/station/findAll?page=0&size=300` (Gdańsk 729, 731, 736).
- **NBP**: `usd`, `gbp`, `chf`, `czk`, … in place of `eur`.

## With a setting

Any other API needs a few lines in `Settings.JsonLists` ([how to write them](https://github.com/yhymid/XFeeder/blob/Beta/docs/json-lists.md)). Prices of games on GOG, a post when one changes:

| What | Address |
|---|---|
| GOG: games with a word in the name | https://catalog.gog.com/v1/catalog?limit=20&query=like:witcher&countryCode=PL&locale=en-US&currencyCode=PLN&order=desc:score |

```json
{
  "Settings": {
    "JsonLists": {
      "https://catalog.gog.com/v1/catalog": {
        "items": "products",
        "title": "{title}: {price.final}",
        "text": "{developers}, {genres.name}<br>**Without the discount:** {price.base}",
        "image": "coverHorizontal",
        "link": "https://www.gog.com/en/game/{slug}",
        "id": "id",
        "watch": "price.final"
      }
    }
  }
}
```

- **GOG's catalog** takes the filters of the shop's own page: `query=like:…`, `discounted=eq:true`, `price=between:0,20`, `genres=in:rpg`, `order=desc:trending`, `order=desc:storeReleaseDate`. Titles and genres come in the language of `locale`, prices in `currencyCode`.
**New laws in Poland**, as the Sejm publishes them (checked 2027-01-01; no key, its `robots.txt` allows it):

| What | Address |
|---|---|
| Laws (*ustawy*), the newest first | https://api.sejm.gov.pl/eli/acts/search?publisher=DU&type=Ustawa&limit=20&sortBy=promulgation&sortDir=desc |
| All acts of the *Dziennik Ustaw*, regulations too: several a day | the same without `type=Ustawa&` |

```json
{
  "Settings": {
    "JsonLists": {
      "https://api.sejm.gov.pl/eli/acts/search": {
        "items": "items",
        "title": "title",
        "text": "**{displayAddress}** · {status}<br>**In force from:** {entryIntoForce}<br>**By:** {releasedBy}",
        "link": "https://isap.sejm.gov.pl/isap.nsf/DocDetails.xsp?id={address}",
        "id": "address",
        "date": "promulgation",
        "categories": "keywords"
      }
    }
  }
}
```

- **Laws**: the categories of a post are the Sejm's keywords, so `"Filters": { "Include": ["podat", "zasiłek"] }` keeps what is about taxes and benefits. The page behind "Open" has the text as a PDF; it checks for bots, so `FullText` adds nothing.
- XFeeder reads some APIs by itself, when they call things by the usual names. Try `xfeeder preview <address>` first.

## Left out

| Site | Why (2026-12-25) |
|---|---|
| CheapShark, FreeToGame | their robots.txt keeps programs out of `/api/`, though both have a page on how to use it |
| Fanatical | "Request blocked" |
