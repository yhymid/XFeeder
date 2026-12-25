# Listy JSON: dowolne API jako feed

*[English version](json-lists.md)*

Wiele stron nie ma feedu, ale ma API: adres, który odpowiada JSON-em. XFeeder czyta go sam, gdy
wszystko nazywa się tak jak zwykle (`title`, `url`, `published_at`, …). Dla pozostałych
`Settings.JsonLists` mówi, gdzie jest tytuł, link i reszta. Opcje opisuje
[configuration.pl.md](configuration.pl.md#4-settings-ustawienia-ogólne); tu są przykłady do
skopiowania. Każdy został wypróbowany 25 grudnia 2026.

## Jak to napisać

1. Otwórz adres w przeglądarce. Poszukaj listy i tego, co jest w jednym jej wpisie.
2. Adres wpisz w `RSS` kanału, a jego początek (bez `?…`) w `JsonLists`.
3. `items` to droga do listy, `title` to, jak nazywa się wpis; potem reszta, której chcesz.
4. `xfeeder preview <adres>` pokazuje wpisy. `xfeeder --check-config` znajduje pomyłki.

Droga do czegoś to jego nazwy z kropkami: `mission.description` to `description` w `mission`.
W klamrach jest to tekst: `"{name} ({status.name})"`. Kilka dróg w nawiasach `[…]` znaczy: pierwsza,
która coś daje.

## Starty rakiet

[The Space Devs](https://thespacedevs.com/llapi) pozwala bez klucza na 15 zapytań na godzinę, więc daj
kanałowi `"TimeChecker": 15` albo więcej. `net` to godzina startu: jest śledzona, więc przełożony
start przychodzi znowu, razem z tym, kiedy miał być.

Adres: `https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10`

```json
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
}
```

## Ceny gier na GOG

Post na każdą nową grę w odpowiedzi i na każdą zmianę ceny, w górę i w dół, z tym, ile było. Adres
pyta o to, co chcesz: `query=like:witcher` to nazwa, `discounted=eq:true` tylko przecenione,
`countryCode` i `currencyCode` ceny w twoim kraju.

Adres: `https://catalog.gog.com/v1/catalog?limit=20&query=like:witcher&countryCode=PL&locale=pl-PL&currencyCode=PLN&order=desc:score`

```json
"https://catalog.gog.com/v1/catalog": {
  "items": "products",
  "title": "{title}: {price.final}",
  "text": "{developers}, {genres.name}<br>**Bez zniżki:** {price.base}",
  "image": "coverHorizontal",
  "link": "https://www.gog.com/pl/game/{slug}",
  "id": "id",
  "watch": "price.final"
}
```

## Gry z anti-cheatem na Linuksie i Steam Decku

[Are We Anti-Cheat Yet?](https://areweanticheatyet.com/) prowadzi listę 1167 gier z anti-cheatem i tego,
czy działają: Supported (wspierana), Running (działa), Planned (w planach), Broken (nie działa), Denied
(odmowa). Post przychodzi, gdy gra dostanie inny stan, i na każdą nową grę na liście.

Adres: `https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/master/games.json`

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

## Słowa na Hacker News

Każda nowa historia ze słowem w środku, z [wyszukiwarki](https://hn.algolia.com/api) tej strony.

Adres: `https://hn.algolia.com/api/v1/search_by_date?tags=story&query=rust&hitsPerPage=20`

```json
"https://hn.algolia.com/api/v1/search_by_date": {
  "items": "hits",
  "title": "title",
  "link": ["url", "https://news.ycombinator.com/item?id={objectID}"],
  "text": "{story_text}<br><a href=\"https://news.ycombinator.com/item?id={objectID}\">Komentarze ({num_comments})</a>",
  "date": "created_at",
  "author": "author",
  "id": "objectID"
}
```

## Euro i złoto z NBP

[NBP](https://api.nbp.pl/) ma nową tabelę w każdy dzień roboczy.

Adres: `https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json`

```json
"https://api.nbp.pl/api/exchangerates/rates/a/eur/": {
  "items": "rates",
  "title": "Euro: {mid} zł",
  "text": "Tabela {no}",
  "date": "effectiveDate",
  "id": "no"
}
```

Adres: `https://api.nbp.pl/api/cenyzlota/last/5/?format=json`

```json
"https://api.nbp.pl/api/cenyzlota/": {
  "title": "Złoto: {cena} zł/g",
  "date": "data",
  "id": "data"
}
```

## Powietrze na stacji w Polsce

Odpowiedź nie jest listą, tylko jedną rzeczą: bez `items` ona sama jest wpisem. Śledzone jest słowo
opisujące powietrze, więc post przychodzi, gdy zrobi się lepiej albo gorzej, a nie, gdy jest tak samo.
Numery stacji są na [mapie GIOŚ](https://powietrze.gios.gov.pl/pjp/current).

Adres: `https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729`

```json
"https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729": {
  "title": "Powietrze w Gdańsku: {AqIndex.Nazwa kategorii indeksu}",
  "id": "{AqIndex.Identyfikator stacji pomiarowej}",
  "watch": "{AqIndex.Nazwa kategorii indeksu}"
}
```

## O czym pamiętać

- API jest dla programów, ale nie zawsze dla twojego: sprawdź jego zasady i to, jak często wolno
  pytać, i daj kanałowi `TimeChecker`, który się w tym mieści.
- XFeeder nie wysyła kluczy: API, które chce klucza w nagłówku, jest poza zasięgiem.
- `id` i `watch` odróżniają wpisy. Gdy zmienisz je później albo dodasz ustawienie do źródła, które już
  śledzisz, to, co jest wtedy na liście, liczy się jako widziane.
