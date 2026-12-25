# JSON lists: any API as a feed

*[Polska wersja](json-lists.pl.md)*

Many sites have no feed but an API: an address that answers with JSON. XFeeder reads it by itself
when it calls things by the usual names (`title`, `url`, `published_at`, …). For the others
`Settings.JsonLists` says where the title, the link and the rest are. The options are in
[configuration.md](configuration.md#4-settings-general-settings); this page has examples to copy. Each was
tried on 25 December 2026.

## How to write one

1. Open the address in a browser. Look for the list and for what is in one entry of it.
2. Put the address in the `RSS` of a channel, and its beginning (without `?…`) in `JsonLists`.
3. `items` is the way to the list, `title` what an entry is called; then what else you want.
4. `xfeeder preview <address>` shows the entries. `xfeeder --check-config` finds slips.

A way to something is its names with dots between them: `mission.description` is `description` in
`mission`. With braces it is a text: `"{name} ({status.name})"`. Several ways in `[…]`: the first
that gives something.

## Launches into space

[The Space Devs](https://thespacedevs.com/llapi) allow 15 questions an hour without a key, so give the
channel `"TimeChecker": 15` or more. `net` is the time of the launch: watched, so a launch that is
put off comes again, with the time it had.

Address: `https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10`

```json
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
}
```

## Prices of games on GOG

A post for each new game in the answer, and one when a price changes, up or down, with what it was.
The address asks for what you like: `query=like:witcher` a name, `discounted=eq:true` only what is on
sale, `countryCode` and `currencyCode` the prices of your country.

Address: `https://catalog.gog.com/v1/catalog?limit=20&query=like:witcher&countryCode=PL&locale=en-US&currencyCode=PLN&order=desc:score`

```json
"https://catalog.gog.com/v1/catalog": {
  "items": "products",
  "title": "{title}: {price.final}",
  "text": "{developers}, {genres.name}<br>**Without the discount:** {price.base}",
  "image": "coverHorizontal",
  "link": "https://www.gog.com/en/game/{slug}",
  "id": "id",
  "watch": "price.final"
}
```

## Games with an anti-cheat, on Linux and the Steam Deck

[Are We Anti-Cheat Yet?](https://areweanticheatyet.com/) keeps a list of 1,167 games with an
anti-cheat and whether they run: Supported, Running, Planned, Broken, Denied. A post when a game gets
another state, and for each game that is new in the list.

Address: `https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/master/games.json`

```json
"https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/": {
  "title": "{name}: {status}",
  "text": "**Anti-cheat:** {anticheats}<br>{updates.-1.name}<br>{notes.*.0}",
  "image": ["logo", "https://cdn.cloudflare.steamstatic.com/steam/apps/{storeIds.steam}/header.jpg"],
  "link": "https://areweanticheatyet.com/game/{slug}",
  "date": "dateChanged",
  "categories": "status",
  "id": "slug",
  "watch": "status"
}
```

## Words on Hacker News

Every new story with a word in it, from [the search](https://hn.algolia.com/api) of the site.

Address: `https://hn.algolia.com/api/v1/search_by_date?tags=story&query=rust&hitsPerPage=20`

```json
"https://hn.algolia.com/api/v1/search_by_date": {
  "items": "hits",
  "title": "title",
  "link": ["url", "https://news.ycombinator.com/item?id={objectID}"],
  "text": "{story_text}<br><a href=\"https://news.ycombinator.com/item?id={objectID}\">Comments ({num_comments})</a>",
  "date": "created_at",
  "author": "author",
  "id": "objectID"
}
```

## The euro and gold of the Polish central bank

[NBP](https://api.nbp.pl/) has a new table on each working day.

Address: `https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json`

```json
"https://api.nbp.pl/api/exchangerates/rates/a/eur/": {
  "items": "rates",
  "title": "Euro: {mid} zł",
  "text": "Table {no}",
  "date": "effectiveDate",
  "id": "no"
}
```

Address: `https://api.nbp.pl/api/cenyzlota/last/5/?format=json`

```json
"https://api.nbp.pl/api/cenyzlota/": {
  "title": "Gold: {cena} zł/g",
  "date": "data",
  "id": "data"
}
```

## The air of a station in Poland

The answer is no list but one thing: without `items` it is the entry. What is watched is the word for
the air, so there is a post when it gets better or worse and none while it stays. The numbers of the
stations are on [the map of the inspectorate](https://powietrze.gios.gov.pl/pjp/current).

Address: `https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729`

```json
"https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729": {
  "title": "Air in Gdańsk: {AqIndex.Nazwa kategorii indeksu}",
  "id": "{AqIndex.Identyfikator stacji pomiarowej}",
  "watch": "{AqIndex.Nazwa kategorii indeksu}"
}
```

## What to mind

- An API is made for programs, but not always for yours: look at its terms and how often it may be
  asked, and give the channel a `TimeChecker` that keeps to it.
- XFeeder sends no keys: an API that wants one in a header is out of reach.
- `id` and `watch` tell entries apart. When you change them later, or add the setting for a source
  that you follow already, what its list has then counts as seen.
