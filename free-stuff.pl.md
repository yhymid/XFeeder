# Za darmo: darmowe gry i Game Pass

[← Spis](README.pl.md) · [English](free-stuff.md)

Sprawdzone **2026-11-23** anonimowymi zapytaniami GET, rynek **PL / PLN**. Wszystkie źródła to oficjalne backendy sklepów. Tylko Xbox Wire to prawdziwy feed RSS; cała reszta to JSON i wymaga adaptera.

## Podsumowanie

| Sklep | Oficjalne źródło | Co daje | Data końca? | Stan | Zapasowe |
|---|---|---|---|---|---|
| Epic Games | https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=PL&allowCountries=PL | obecne i nadchodzące darmowe gry, ceny w PLN, obrazki | ✅ początek + koniec | ✅ 200 | https://store.epicgames.com/en-US/free-games |
| Steam: na zawsze | `https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json=…` (niżej) | AppID ze zniżką 99–100 % | ✅ przez GetItems | ✅ 200 | `store.steampowered.com/search/results/?maxprice=free&specials=1&infinite=1&cc=pl` |
| Steam: darmowe weekendy i rozdania każdej gry | `steampics://free?cc=pl` (XFeeder pyta samego Steama, które pakiety się zmieniły; bez klucza i konta) | każdy z nich, z `"SteamPics": { "Live": true }` kilka sekund po rozpoczęciu | ✅ | ✅ (Beta 801a458, 2026-12-23) | https://store.steampowered.com/api/featuredcategories/?cc=pl&l=english + GetItems `free_weekend`: tylko wyróżnione |
| GOG | https://catalog.gog.com/v1/catalog?limit=48&price=between:0,0&discounted=eq:true&productType=in:game,pack,dlc&countryCode=PL&locale=en-US&currencyCode=PLN&order=desc:trending&page=1 | gra rozdawana na stronie głównej GOG-a (od Bety 38b5ee6) i pozycje z katalogu ze zniżką 100 % | ✅ rozdania, ❌ katalogu | ✅ 200 | samo rozdanie: `https://www.gog.com/#giveaway` |
| Steam: wyprzedaże i festy | https://partner.steamgames.com/doc/marketing/upcoming_events (kalendarz Valve dla twórców) | cztery wyprzedaże całego sklepu, Next Fest (dema), około 20 festów jednego rodzaju gier w roku, na miesiące naprzód | ✅ początek i koniec | ✅ 200 (26.12.2026: 5 wpisów, Next Fest w lutym 2027 odwołany) | — |
| Xbox PC Game Pass | `https://catalog.gamepass.com/sigls/v2?id=<LIST>&language=en-us&market=PL` | listy id (bez dat) | ❌ porównywać listy między sprawdzeniami | ✅ 200 | RSS Xbox Wire https://news.xbox.com/en-us/feed/ |
| Inne sklepy (itch.io, IndieGala, rozdawnictwa GOG, klucze Steam, …) | https://www.gamerpower.com/api/giveaways?type=game | aktywne rozdawnictwa, wartość, kroki odbioru | ✅ `end_date` (albo `N/A`) | ✅ 200 | `/api/filter?platform=…&type=game` |
| Prime Gaming / Luna | brak: aplikacja JS z prywatnym API | — | — | ❌ | wiadomości o tym jako powiadomienie z pozostałych feedów: [alerts.pl.md](alerts.pl.md) |
| Darmowe gry Ubisoftu / EA | brak publicznego | — | — | ❌ | — |

Źródła społeczności: SteamDB zwraca botom 403, a RSS r/FreeGameFindings zwraca 404 albo 429. [GamerPower](https://www.gamerpower.com/api-read) działa (sprawdzone **2026-11-28**, niżej).

XFeeder czyta Epic, Steam (do zatrzymania), GOG i GamerPower od Bety 95be43f (`parseFreeGames`), a darmowe weekendy Steama od 801a458 (`steampics://free`).

## Epic Games

- Feed **zawiera też zwykłe promocje**. `discountPercentage` to procent, który **płacisz**, więc „za darmo” oznacza:
  - wpis `promotions.promotionalOffers[].promotionalOffers[]` z `discountSetting.discountPercentage == 0`,
  - `startDate <= teraz < endDate`,
  - oraz `price.totalPrice.discountPrice == 0`.
- Nadchodzące oferty są w `upcomingPromotionalOffers` o tej samej strukturze. Jedna gra może mieć kilka ofert, więc sprawdzaj wszystkie.
- Jeśli `originalPrice == 0`, to gra free-to-play wstawiona w miejsce promocji. Oznacz ją albo pomiń.
- Link do sklepu: `https://store.epicgames.com/en-US/p/<slug>`. Slug weź z:
  1. `offerMappings[pageType=productHome].pageSlug`
  2. a jeśli go nie ma, z `catalogNs.mappings[…].pageSlug`
  3. a jeśli i tego nie ma, z `productSlug`
  - Nigdy nie używaj `urlSlug`, gdy jest 32-znakowym id szesnastkowym.
- Obrazki: `keyImages[type=OfferImageWide]` na duży obrazek, `OfferImageTall` / `Thumbnail` na mały.
- Oferta zmienia się w każdy czwartek o 16:00 UTC, a w drugiej połowie grudnia codziennie (sprawdzone od 18 do 26.12.2026). Gra-niespodzianka jest na liście jako `Mystery Game 11 - Holiday Sale 2026`, bez sluga i ceny, swoją nazwę dostaje mniej więcej godzinę przed rozdaniem (DEATHLOOP 25.12.2026 między 15:00 a 15:05 UTC) i jest darmowa przez 24 godziny. XFeeder wysyła ją, gdy znana jest nazwa, i jeszcze raz, gdy można ją odebrać (od Bety 81f8d26, `Settings.GiveawayStarts`).
- Klucz do odsiewania duplikatów: `epic:<id>:<startDate>`.

## Steam

Na zawsze za darmo. Nie trzeba klucza API. Używaj `min_discount_percent: 99`, bo **100 jest ignorowane** i zwraca wszystkie 325 tys. pozycji:

```
https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={"query":{"start":0,"count":50,"filters":{"price_filters":{"min_discount_percent":99},"type_filters":{"include_apps":true,"include_dlc":true}}},"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_basic_info":true,"include_assets":true,"include_all_purchase_options":true}}
```

Szczegóły dowolnego AppID:

```
https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={"ids":[{"appid":<APPID>}],"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_assets":true,"include_release":true,"include_platforms":true,"include_all_purchase_options":true,"include_basic_info":true}}
```

GetItems zwraca:
- `best_purchase_option.final_price_in_cents`, `original_price_in_cents`, `formatted_*` (np. „62,69 zł”);
- `active_discounts[].discount_end_date` (czas unix: „za darmo do”);
- `free_weekend {start_time, end_time}`;
- `assets.asset_url_format`, który daje obrazki pod `https://shared.akamai.steamstatic.com/store_item_assets/`.

Jak odróżnić oferty:

| Oferta | Warunek |
|---|---|
| Na zawsze za darmo | `final == 0` i `original > 0` |
| Darmowy weekend | cena nie jest 0, ale `free_weekend` jest ustawione |
| Darmowe DLC | na zawsze za darmo, a typ pozycji to nie „game” |
| Stałe free-to-play | ustawione `is_free`: **ignoruj** |

Klucz do odsiewania duplikatów: `steam:<appid>:<discount_end_date | free_weekend.start_time>`.

## GOG

- Samo `price=between:0,0` zwraca pozycje darmowe na stałe (dema, F2P), więc zawsze dodawaj `discounted=eq:true`.
- Za darmo oznacza `price.finalMoney.amount == "0.00"` i `baseMoney.amount > 0`. Link jest w `storeLink`.
- API nie ma daty końca, więc zapisuj, kiedy każdą pozycję zobaczono pierwszy i ostatni raz.
- `www.gog.com/en/games/ajax/filtered` jest **martwe** (404).
- **Rozdania nie ma w katalogu**: sprawdzone 26.12.2026, gdy za darmo była Memoria. Katalog podaje ją za 6,39 zł, a za 0 nie ma w nim nic. Jest na stronie głównej, która składa się z sekcji (robots.txt na to pozwala):
  - `https://sections.gog.com/v1/pages/2f?countryCode=PL&locale=pl-PL&currencyCode=PLN`: sekcje z ich id, 1,3 KB; gdy coś jest rozdawane, jest wśród nich `sectionType` = `GIVEAWAY_SECTION`.
  - `https://sections.gog.com/v1/pages/2f/sections/<sectionId>?countryCode=PL&locale=pl-PL&currencyCode=PLN`: `properties.endDate` (ze strefą, `+02:00` także zimą) i `properties.product` (id, tytuł, slug, obrazek, tagi, systemy, ocena, zwykła cena), 1,3 KB.
  - Odbiera się ją na `https://www.gog.com/#giveaway` po zalogowaniu; endpoint odbierania bez logowania odpowiada 401.
- Pomocnicze:
  - `https://api.gog.com/products/<id>?locale=en-US` (jego robots.txt mówi `Disallow: /`)
  - `https://api.gog.com/products/<id>/prices?countryCode=PL`
- Klucz do odsiewania duplikatów: `gog:<id>:<first_seen_date>`.

## GamerPower (inne sklepy)

Sprawdzone **2026-11-28**. Publiczne API JSON bez klucza: darmowe do użytku prywatnego i komercyjnego **pod warunkiem aktywnego linku do GamerPower.com**, najwyżej 10 zapytań na sekundę.

- `https://www.gamerpower.com/api/giveaways?type=game`: tablica JSON (21 aktywnych 2026-11-28: itch.io, IndieGala, GOG, klucze Steam, Epic). Brak wyników daje HTTP 201 i `{"status":0,"status_message":"No active giveaways…"}`.
- Pola: `id`, `title`, `worth` (`$2.99` albo `N/A`), `image`, `description`, `instructions` (kroki z `\r\n`), `open_giveaway_url`, `gamerpower_url`, `published_date` i `end_date` (`YYYY-MM-DD HH:MM:SS` albo `N/A`), `platforms` (`PC, Itch.io, DRM-Free`), `status` (`Active`).
- `gamerpower_url` bywa `https://www.gamerpower.com/n-a`: wtedy trzeba wziąć `open_giveaway_url`.
- Lista zawiera też darmowe gry Epic, więc kanał z backendem Epic powinien odrzucać wpisy `Epic Games Store` (XFeeder sam wysyła taką grę raz: `Settings.OncePerChannel`).
- **Jej godziny to czas Nowego Jorku** (sprawdzone 2026-12-26): gry Epica z 22 i 25 grudnia, darmowe od 16:00 UTC, mają `published_date` 11:05 i 11:01, a czytana jako UTC data jest przy nowym wpisie o 5 h 20 min za stara. `end_date` to prawie zawsze `23:59:00` (21 z 24): liczy się tylko dzień, bo oferty samego Epica kończą się o 16:00 UTC. XFeeder czyta jedno i drugie tak od Bety fcbe778.
- Klucz deduplikacji: `gamerpower:<id>`.

## Xbox PC Game Pass

Listy zawierają tylko id, bez dat, więc nowe pozycje znajduje się przez porównanie zbioru id z poprzednim sprawdzeniem. **Listy PC różnią się od list konsolowych**:

| Lista | id listy PC | id listy konsolowej |
|---|---|---|
| Cały PC Game Pass (bez EA Play) | `fdd9e2a7-0fee-49f6-ad69-4354098401ff` | `f6f1f99f-9b49-4ccd-b3bf-4d9767a77f5e` |
| Wszystko, z EA Play | `609d944c-d395-4c0a-9ea4-e9f39b52c1ad` | — |
| Ostatnio dodane | **`3fdd7f57-7092-4b65-bd40-5a9dac1b2b84`** | `f13cf6b4-57e6-4459-89df-6aec18cf0538` |
| Wkrótce | **`4165f752-d702-49c8-886b-fb57936f6bae`** | `095bda36-f5cd-43f2-9ee1-0a72f371fb96` |
| Wkrótce znikną | **`cc7fc951-d00f-410e-9e02-5e4628e04163`** | `393f05bf-e596-4ef6-9487-6d4fa0eab987` |
| EA Play | **`1d33fbb9-b895-4732-a8ca-a55c8b99fa2c`** | `b8900d09-a491-44cc-916e-32b5acae621b` |

- Id list pochodzą z wiedzy społeczności, ale ich tytuły i zawartość sprawdzono 2026-11-23. Microsoft może je zmienić, więc ostrzegaj, gdy lista zwróci 404 albo zmieni się jej `title`.
- Tytuły i obrazki dla id:
  - Endpoint: `https://displaycatalog.mp.microsoft.com/v7.0/products?bigIds=<id1>,<id2>&market=PL&languages=en-us&MS-CV=DGU1mcuYo0WMMp+F.1`.
  - Około 10 id na wywołanie; odpowiedzi są duże.
  - Zapisuj wyniki, bo id się nie zmieniają.
- Pola:
  - `LocalizedProperties[0].ProductTitle` i `ShortDescription`.
  - `Images[]`: Uri zaczyna się od `//`, więc dodaj `https:`. `TitledHeroArt` to najlepszy obrazek do posta.
  - PC czy konsola: `PlatformDependencies[].PlatformName`, gdzie `Windows.Desktop` oznacza PC.
- Link do sklepu: `https://www.xbox.com/en-US/games/store/<slug>/<BigId>`.
- Klucz do odsiewania duplikatów: `gp:<list>:<BigId>`.

## Proponowany post

- **Autor:** nazwa sklepu.
- **Tytuł:** „ZA DARMO: \<gra\>”, z linkiem do sklepu.
- **Treść:** krótki opis.
- **Pola:**
  - „Za darmo do”: czas Discorda `<t:UNIX:F>`, który każdy czytelnik widzi we własnej strefie czasowej.
  - Cena oryginalna, przekreślona, obok 0 zł.
  - Rodzaj: na zawsze / darmowy weekend / darmowe DLC / Game Pass.
- **Obrazek:** szeroka grafika.
- **Stopka:** źródło.
