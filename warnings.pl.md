# Ostrzeżenia: pogoda, rzeki i inne zagrożenia

[← Spis](README.pl.md) · [English](warnings.md)

Co służby, które ostrzegają ludzi, publikują dla programów. Sprawdzone **2026-12-25** zwykłymi publicznymi zapytaniami GET, bez klucza i bez logowania.

XFeeder czyta je wszystkie od Beta b2a65e2 (`alarms.rs`): jeden post na każde ostrzeżenie, ze stopniem (🟡, 🟠, 🔴), tym, co ma nadejść, od kiedy do kiedy i gdzie.

**To nie jest alarm.** Wyłączona maszyna przed niczym nie ostrzeże: zostaw w telefonie oficjalne powiadomienia (*Alert RCB*, *Regionalny System Ostrzegania*).

```json
{
  "Webhook": "${DISCORD_WEBHOOK_WARNINGS}",
  "TimeChecker": 10,
  "RSS": [
    "https://danepubliczne.imgw.pl/api/data/warningsmeteo#krakowski",
    "https://danepubliczne.imgw.pl/api/data/warningshydro#malopolskie",
    "https://komunikaty.tvp.pl/komunikaty/malopolskie/wszystkie"
  ]
}
```

## Polska

| Służba | Adres | Co jest na liście |
|---|---|---|
| IMGW, pogoda | `https://danepubliczne.imgw.pl/api/data/warningsmeteo` | burze, wiatr, deszcz, śnieg, oblodzenie, mgła, upał, mróz, według powiatów; 2–10 KB |
| IMGW, rzeki | `https://danepubliczne.imgw.pl/api/data/warningshydro` | wezbrania i susza, według rzek i województw; 8 KB |
| RSO, wszystko | `https://komunikaty.tvp.pl/komunikaty/wszystkie/wszystkie` | komunikaty urzędów wojewódzkich, a wśród nich te z IMGW; tego dnia 86 |

- **Powiaty i województwa** przy IMGW idą po `#`: z nazwy (`krakowski`, `Kraków`, `malopolskie`) albo z numeru GUS (`1206`, `12`), kilka po przecinkach. `level=2` pomija pierwszy stopień (jest nim zimowa mgła).
- **RSO według województw**: `dolnoslaskie`, `kujawsko-pomorskie`, `lodzkie`, `lubelskie`, `lubuskie`, `malopolskie`, `mazowieckie`, `opolskie`, `podkarpackie`, `podlaskie`, `pomorskie`, `slaskie`, `swietokrzyskie`, `warminsko-mazurskie`, `wielkopolskie`, `zachodniopomorskie` albo `wszystkie`.
- **RSO według rodzaju**: `meteorologiczne`, `hydrologiczne`, `informacje-drogowe`, `ogolne` (woda pitna, powietrze, policja), `atak-z-powietrza` albo `wszystkie`. Gdy w jednym kanale są obie służby, ostrzeżenie IMGW przyjdzie dwa razy: weź wtedy z RSO rodzaje inne niż `meteorologiczne`.
- **IMGW odpowiada 404** z `{"status":false}`, gdy żadne ostrzeżenie nie obowiązuje. Jego godziny są według zegara w Polsce, choć nic o tym nie mówi.
- **Zasady IMGW**: za darmo do celów prywatnych; post musi podać źródło i to, że dane zostały przetworzone, co XFeeder robi.

## Europa: MeteoAlarm

`https://feeds.meteoalarm.org/api/v1/warnings/<lista>`, od służb pogodowych 39 krajów. Po `#` region z nazwy (albo jej części) lub z `EMMA_ID`, `level=2`, `lang=de`.

| Kraj | W adresie | Rozmiar 2026-12-25 | Języki tekstów |
|---|---|---|---|
| Andora | `feeds-andorra` | 451 KB | ca-ES, es-ES, fr-FR, en-GB |
| Austria | `feeds-austria` | 161 KB | de-DE, en-GB |
| Belgia | `feeds-belgium` | 85 KB | nl-BE, fr-BE, en-GB, de-DE |
| Bośnia i Hercegowina | `feeds-bosnia-herzegovina` | 83 KB | en, bs |
| Bułgaria | `feeds-bulgaria` | 536 KB | bg, en-GB |
| Chorwacja | `feeds-croatia` | 569 KB | hr-HR, en-GB |
| Cypr | `feeds-cyprus` | — | — |
| Czechy | `feeds-czechia` | 49 KB | cs, en-GB |
| Dania | `feeds-denmark` | 212 KB | da-DK, en-GB |
| Estonia | `feeds-estonia` | 191 KB | en-GB, et-EE |
| Finlandia | `feeds-finland` | 71 KB | fi-FI, sv-SE, en-GB |
| Francja | `feeds-france` | 350 KB | fr-FR, en-GB |
| Niemcy | `feeds-germany` | 4,6 MB | de-DE, en, fr, es, ar, ru, tr, pl |
| Grecja | `feeds-greece` | 333 KB | en-GB, el-GR |
| Węgry | `feeds-hungary` | 418 KB | hu-HU, en-GB |
| Islandia | `feeds-iceland` | 25 KB | is-IS, en-GB |
| Irlandia | `feeds-ireland` | 22 KB | en-GB |
| Izrael | `feeds-israel` | 5,4 MB | en-GB, he-IL |
| Włochy | `feeds-italy` | 1,4 MB | en-GB, it-IT |
| Łotwa | `feeds-latvia` | 311 KB | en-GB, lv |
| Litwa | `feeds-lithuania` | 16 KB | lt-LT, en-GB |
| Luksemburg | `feeds-luxembourg` | — | — |
| Malta | `feeds-malta` | — | — |
| Mołdawia | `feeds-moldova` | 8 KB | en-GB, ro-MD |
| Czarnogóra | `feeds-montenegro` | 17 KB | cnr, en-GB |
| Holandia | `feeds-netherlands` | ponad 34 MB | ? |
| Norwegia | `feeds-norway` | 224 KB | no, en-GB |
| Polska | `feeds-poland` | 909 KB | pl-PL, en-GB |
| Portugalia | `feeds-portugal` | 28 KB | pt-PT, en-GB |
| Macedonia Północna | `feeds-republic-of-north-macedonia` | — | — |
| Rumunia | `feeds-romania` | — | — |
| Serbia | `feeds-serbia` | 979 KB | en-GB, sr, sr-Latn |
| Słowacja | `feeds-slovakia` | 70 KB | sk, en-GB |
| Słowenia | `feeds-slovenia` | 169 KB | en-GB, sl |
| Hiszpania | `feeds-spain` | 2,1 MB | es-ES, en-GB |
| Szwecja | `feeds-sweden` | 118 KB | sv-SE, en-GB |
| Szwajcaria | `feeds-switzerland` | 5,4 MB | en, de, fr, it, rm |
| Ukraina | `feeds-ukraine` | 667 KB | en-GB, uk-UA |
| Wielka Brytania | `feeds-united-kingdom` | 25 KB | en-GB |

- **Na listach jest tydzień ostrzeżeń**, w większości już nieaktualnych, i za każdym razem przychodzą w całości (bez `ETag`): daj im `"TimeChecker": 30` albo więcej. Holenderska jest za duża, żeby ją śledzić. Dla Polski lepsze są listy IMGW.
- MeteoAlarm wymienia ostrzeżenie osobno dla każdego regionu: 208 wpisów o dwóch mgłach w Polsce. XFeeder robi z nich jeden na każdą.
- Feedy Atom obok (`/feeds/meteoalarm-legacy-atom-<kraj>`) nie mają tekstu, a wszystkie ostrzeżenia regionu mają ten sam link. Bierz listy powyżej.
- „—”: w ostatnim tygodniu nie było ostrzeżeń. Odpowiedzią jest wtedy `{"warnings":[]}`.

## Gdzie indziej

| Służba | Adres | Format | Uwagi |
|---|---|---|---|
| Zorza: burze magnetyczne (NOAA) | `https://services.swpc.noaa.gov/products/alerts.json#kp=6` | JSON | ✅ od wersji Beta cceed0c: post, gdy burza jest możliwa, nadchodzi albo trwa, i gdzie w Polsce jest szansa na zorzę. `#kp=6`: od siły, przy której w Polsce jest szansa; cztery posty w grudniu 2026. Bez tego od Kp 5 (klasa G1) |
| Trzęsienia ziemi (USGS) | `https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/significant_week.atom` | Atom | także `4.5_day.atom`, `2.5_day.atom`, … ✅ czytany jak każdy feed |
| Niemiecka służba pogody | `https://www.dwd.de/DWD/warnungen/cap-feed/de/atom.xml` | Atom | ✅ całe teksty, dla całych Niemiec; prosi o 10 sekund między zapytaniami |
| Pogoda w USA (NWS) | `https://api.weather.gov/alerts/active.atom?area=FL` | Atom | ✅ według stanów; jego robots.txt nie wpuszcza robotów, więc jedno sprawdzenie jednego stanu i nic więcej |
