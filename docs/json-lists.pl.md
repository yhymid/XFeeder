# Listy JSON: dowolne API jako feed

*[English version](json-lists.md)*

Wiele stron nie ma feedu, ale ma API: adres, który odpowiada JSON-em. XFeeder czyta go sam, gdy
wszystko nazywa się tak jak zwykle (`title`, `url`, `published_at`, …), a API z pierwszej tabeli po
prostu zna. Dla pozostałych `Settings.JsonLists` mówi, gdzie jest tytuł, link i reszta. Opcje opisuje
[configuration.pl.md](configuration.pl.md#4-settings-ustawienia-ogólne); tu są przykłady do
skopiowania. Wszystko zostało wypróbowane 25 grudnia 2026.

## Co działa bez ustawień

Wpisz adres w `RSS` kanału i nic więcej.

| Adres | Post przychodzi |
|---|---|
| `https://www.protondb.com/app/1245620` | gdy zmieni się ocena gry na [ProtonDB](https://www.protondb.com/), czyli to, jak działa na Linuksie i Steam Decku. Strona gry, po jednym adresie na grę |
| `https://areweanticheatyet.com/` | gdy jedna z 1167 gier z anti-cheatem dostanie na Linuksie inny stan (Supported – wspierana, Running – działa, Planned – w planach, Broken – nie działa, Denied – odmowa), i na każdą nową grę na liście |
| `https://hn.algolia.com/?query=rust` | na każdą nową historię na Hacker News z tym słowem: to adres tamtejszej wyszukiwarki |
| `https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10` | na każdy start rakiety i znowu, gdy zostanie przełożony. Wolno pytać 15 razy na godzinę: `"TimeChecker": 15` albo więcej |
| `https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json` | w każdy dzień roboczy, kurs euro (`eur`, `usd`, `gbp`, …) w NBP |
| `https://api.nbp.pl/api/cenyzlota/last/5/?format=json` | w każdy dzień roboczy, cena złota w NBP |
| `https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729` | gdy powietrze na stacji zrobi się lepsze albo gorsze. Numery są na [mapie GIOŚ](https://powietrze.gios.gov.pl/pjp/current) |

To, co wpiszesz dla któregoś z nich w `JsonLists`, ma pierwszeństwo. (Nie dotyczy to list darmowych
gier i przecen GOG i Steama, gdy wpiszesz ich adres bez `?…`: to adres całego katalogu.)

## Jak to napisać

1. Otwórz adres w przeglądarce. Poszukaj listy i tego, co jest w jednym jej wpisie.
2. Adres wpisz w `RSS` kanału, a jego początek (bez `?…`) w `JsonLists`.
3. `items` to droga do listy, `title` to, jak nazywa się wpis; potem reszta, której chcesz.
4. `xfeeder preview <adres>` pokazuje wpisy. `xfeeder --check-config` znajduje pomyłki.

Droga do czegoś to jego nazwy z kropkami: `mission.description` to `description` w `mission`.
W klamrach jest to tekst: `"{name} ({status.name})"`. Kilka dróg w nawiasach `[…]` znaczy: pierwsza,
która coś daje.

## Starty rakiet

Tak XFeeder czyta [The Space Devs](https://thespacedevs.com/llapi), wypisane w całości. `net` to godzina
startu: widać ją w czasie czytającego (`starts`) i jest śledzona, więc przełożony start przychodzi
znowu, razem z tym, kiedy miał być.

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

## Powietrze na stacji w Polsce

Odpowiedź nie jest listą, tylko jedną rzeczą: bez `items` ona sama jest wpisem. Śledzone jest słowo
opisujące powietrze, więc post przychodzi, gdy zrobi się lepiej albo gorzej, a nie, gdy jest tak samo.
Dzięki ustawieniu w tytule jest nazwa miejsca, a nie numer stacji.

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
