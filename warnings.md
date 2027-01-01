# Warnings: weather, rivers and other dangers

[← Index](README.md) · [Polski](warnings.pl.md)

What the services that warn people publish for programs. Checked **2026-12-25** with plain public GET requests, no key and no login.

XFeeder reads all of them since Beta b2a65e2 (`alarms.rs`): one post for each warning, with its level (🟡, 🟠, 🔴), what is to come, from when until when, and where.

**This is no alarm.** A machine that is off warns of nothing: keep the official alerts on your phone (in Poland *Alert RCB*, *Regionalny System Ostrzegania*).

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

## Poland

| Service | Address | What it lists |
|---|---|---|
| IMGW, weather | `https://danepubliczne.imgw.pl/api/data/warningsmeteo` | storms, wind, rain, snow, ice, fog, heat, frost, by county; 2–10 KB |
| IMGW, rivers | `https://danepubliczne.imgw.pl/api/data/warningshydro` | high water and drought, by river and voivodeship; 8 KB |
| RSO, everything | `https://komunikaty.tvp.pl/komunikaty/wszystkie/wszystkie` | the messages of the voivodes' offices, with IMGW's among them; 86 on this day |

- **Counties and voivodeships** go after `#` at IMGW: by name (`krakowski`, `Kraków`, `malopolskie`), or by the number of the statistical office (`1206`, `12`), several with commas. `level=2` leaves out the first level (a fog in winter is one).
- **RSO by voivodeship**: `dolnoslaskie`, `kujawsko-pomorskie`, `lodzkie`, `lubelskie`, `lubuskie`, `malopolskie`, `mazowieckie`, `opolskie`, `podkarpackie`, `podlaskie`, `pomorskie`, `slaskie`, `swietokrzyskie`, `warminsko-mazurskie`, `wielkopolskie`, `zachodniopomorskie`, or `wszystkie` (all).
- **RSO by kind**: `meteorologiczne` (weather), `hydrologiczne` (rivers), `informacje-drogowe` (roads), `ogolne` (drinking water, air, the police), `atak-z-powietrza` (attacks from the air), or `wszystkie`. With both services in one channel a warning of IMGW comes twice: in RSO leave out `meteorologiczne` by taking the other kinds.
- **IMGW answers 404** with `{"status":false}` while no warning is in force. Its times are those of a clock in Poland, without saying so.
- **IMGW's rules**: free in private use; the post has to name the source and that the data were processed, which XFeeder does.

## Europe: MeteoAlarm

`https://feeds.meteoalarm.org/api/v1/warnings/<list>`, from the weather services of 39 countries. After `#` a region by its name (or a part of it) or by its `EMMA_ID`, `level=2`, `lang=de`.

| Country | In the address | Size on 2026-12-25 | Languages of the texts |
|---|---|---|---|
| Andorra | `feeds-andorra` | 451 KB | ca-ES, es-ES, fr-FR, en-GB |
| Austria | `feeds-austria` | 161 KB | de-DE, en-GB |
| Belgium | `feeds-belgium` | 85 KB | nl-BE, fr-BE, en-GB, de-DE |
| Bosnia and Herzegovina | `feeds-bosnia-herzegovina` | 83 KB | en, bs |
| Bulgaria | `feeds-bulgaria` | 536 KB | bg, en-GB |
| Croatia | `feeds-croatia` | 569 KB | hr-HR, en-GB |
| Cyprus | `feeds-cyprus` | — | — |
| Czechia | `feeds-czechia` | 49 KB | cs, en-GB |
| Denmark | `feeds-denmark` | 212 KB | da-DK, en-GB |
| Estonia | `feeds-estonia` | 191 KB | en-GB, et-EE |
| Finland | `feeds-finland` | 71 KB | fi-FI, sv-SE, en-GB |
| France | `feeds-france` | 350 KB | fr-FR, en-GB |
| Germany | `feeds-germany` | 4.6 MB | de-DE, en, fr, es, ar, ru, tr, pl |
| Greece | `feeds-greece` | 333 KB | en-GB, el-GR |
| Hungary | `feeds-hungary` | 418 KB | hu-HU, en-GB |
| Iceland | `feeds-iceland` | 25 KB | is-IS, en-GB |
| Ireland | `feeds-ireland` | 22 KB | en-GB |
| Israel | `feeds-israel` | 5.4 MB | en-GB, he-IL |
| Italy | `feeds-italy` | 1.4 MB | en-GB, it-IT |
| Latvia | `feeds-latvia` | 311 KB | en-GB, lv |
| Lithuania | `feeds-lithuania` | 16 KB | lt-LT, en-GB |
| Luxembourg | `feeds-luxembourg` | — | — |
| Malta | `feeds-malta` | — | — |
| Moldova | `feeds-moldova` | 8 KB | en-GB, ro-MD |
| Montenegro | `feeds-montenegro` | 17 KB | cnr, en-GB |
| Netherlands | `feeds-netherlands` | over 34 MB | ? |
| Norway | `feeds-norway` | 224 KB | no, en-GB |
| Poland | `feeds-poland` | 909 KB | pl-PL, en-GB |
| Portugal | `feeds-portugal` | 28 KB | pt-PT, en-GB |
| North Macedonia | `feeds-republic-of-north-macedonia` | — | — |
| Romania | `feeds-romania` | — | — |
| Serbia | `feeds-serbia` | 979 KB | en-GB, sr, sr-Latn |
| Slovakia | `feeds-slovakia` | 70 KB | sk, en-GB |
| Slovenia | `feeds-slovenia` | 169 KB | en-GB, sl |
| Spain | `feeds-spain` | 2.1 MB | es-ES, en-GB |
| Sweden | `feeds-sweden` | 118 KB | sv-SE, en-GB |
| Switzerland | `feeds-switzerland` | 5.4 MB | en, de, fr, it, rm |
| Ukraine | `feeds-ukraine` | 667 KB | en-GB, uk-UA |
| United Kingdom | `feeds-united-kingdom` | 25 KB | en-GB |

- **The lists have a week of warnings**, most of them over, and are sent whole each time (no `ETag`): give them `"TimeChecker": 30` or more. The Dutch one is too big to follow. For Poland take IMGW's.
- MeteoAlarm lists a warning once for each region: 208 entries for two fogs in Poland. XFeeder makes one of them.
- The Atom feeds next to it (`/feeds/meteoalarm-legacy-atom-<country>`) have no text, and every warning of a region has the same link. Take the lists above.
- "—": no warning in the last week. The answer is `{"warnings":[]}`.

## Elsewhere

| Service | Address | Format | Notes |
|---|---|---|---|
| The aurora: magnetic storms (NOAA) | `https://services.swpc.noaa.gov/products/alerts.json#kp=6` | JSON | ✅ since Beta cceed0c: a post when a storm is possible, coming or there, and how far south the lights can be seen. `#kp=6`: from the strength with a chance in Poland on; four posts in December 2026. Without it from Kp 5 (class G1) |
| Earthquakes (USGS) | `https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/significant_week.atom` | Atom | also `4.5_day.atom`, `2.5_day.atom`, … ✅ read as any feed |
| German weather service | `https://www.dwd.de/DWD/warnungen/cap-feed/de/atom.xml` | Atom | ✅ whole texts, for all of Germany; asks for 10 seconds between two questions |
| Weather in the USA (NWS) | `https://api.weather.gov/alerts/active.atom?area=FL` | Atom | ✅ by state; its robots.txt keeps crawlers out, so one check of one state and no more |
