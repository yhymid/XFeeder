# JSON lists: any API as a feed

*[Polska wersja](json-lists.pl.md)*

Many sites have no feed but an API: an address that answers with JSON. XFeeder reads it by itself
when it calls things by the usual names (`title`, `url`, `published_at`, …), and it knows the APIs in
the first table. For the others `Settings.JsonLists` says where the title, the link and the rest are.
The options are in [configuration.md](configuration.md#4-settings-general-settings); this page has
examples to copy. Everything here was tried on 25 December 2026.

## What works without a setting

Put the address in the `RSS` of a channel, nothing else.

| Address | A post |
|---|---|
| `https://www.protondb.com/app/1245620` | when the rating of a game on [ProtonDB](https://www.protondb.com/) changes: how well it runs on Linux and the Steam Deck. The page of the game, one address for each |
| `https://areweanticheatyet.com/` | when one of 1,167 games with an anti-cheat gets another state on Linux (Supported, Running, Planned, Broken, Denied), and for each game new in the list |
| `https://hn.algolia.com/?query=rust` | for each new story on Hacker News with that word: the address of its search |
| `https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10` | for each launch into space, and again when it is put off. 15 questions an hour are allowed: `"TimeChecker": 15` or more |
| `https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json` | on each working day, the euro (`eur`, `usd`, `gbp`, …) at the Polish central bank |
| `https://api.nbp.pl/api/cenyzlota/last/5/?format=json` | on each working day, the price of gold there |
| `https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729` | when the air at a station in Poland gets better or worse. The numbers are on [the inspectorate's map](https://powietrze.gios.gov.pl/pjp/current) |

What you write in `JsonLists` for one of these goes before what XFeeder knows. (Not for the lists of
free games and discounts of GOG and Steam, when you write their address without the `?…`: it is the
address of the whole catalog.)

## How to write one

1. Open the address in a browser. Look for the list and for what is in one entry of it.
2. Put the address in the `RSS` of a channel, and its beginning (without `?…`) in `JsonLists`.
3. `items` is the way to the list, `title` what an entry is called; then what else you want.
4. `xfeeder preview <address>` shows the entries. `xfeeder --check-config` finds slips.

A way to something is its names with dots between them: `mission.description` is `description` in
`mission`. With braces it is a text: `"{name} ({status.name})"`. Several ways in `[…]`: the first
that gives something.

## Launches into space

This is how XFeeder reads [The Space Devs](https://thespacedevs.com/llapi), written out. `net` is the
time of the launch: shown in the reader's own time (`starts`) and watched, so a launch that is put
off comes again, with the time it had.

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

## The air of a station in Poland

The answer is no list but one thing: without `items` it is the entry. What is watched is the word for
the air, so there is a post when it gets better or worse and none while it stays. With this the title
has the name of the place instead of the station's number.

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
