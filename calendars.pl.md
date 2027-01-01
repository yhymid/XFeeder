# Kalendarze: post, gdy coś się zaczyna

[← Spis](README.pl.md) · [English](calendars.md)

Sprawdzone **2027-01-01** zwykłymi publicznymi zapytaniami GET, przed każdą stroną jej `robots.txt`, i odczytane podglądem XFeedera. Kalendarz to adres, który kończy się na `.ics` albo `.ical` lub zaczyna od `webcal://`. XFeeder (gałąź `Beta`, od 529497e) przyjmuje go w `RSS`: jeden post na każde wydarzenie, sekundę albo dwie po tym, jak się zaczęło. Jak to działa: [docs/calendars.pl.md](https://github.com/yhymid/XFeeder/blob/Beta/docs/calendars.pl.md).

- **Wcześniej**: `#before=1h` na końcu adresu (`30m`, `1d`, kilka po przecinku: `#before=1d,1h,0`).
- **Gdy ktoś doda wydarzenie**: `#new`.
- **Całe dni** (dni wolne, premiery) nie mają godziny: ich post przychodzi o 8:00, zmienia to `#at=07:30`.
- **Przed nami**: tyle wydarzeń miał kalendarz tego dnia do przodu.

```json
{
  "Webhook": "${DISCORD_WEBHOOK_SPORT}",
  "RSS": ["https://ics.fixtur.es/v2/league/ekstraklasa.ics#before=1h"],
  "Filters": { "Include": ["Legia", "Lech"], "Fields": ["title"] }
}
```

## Sport

| Kalendarz | Adres | Przed nami | O czym |
|---|---|---|---|
| Ekstraklasa | https://ics.fixtur.es/v2/league/ekstraklasa.ics | 144 | każdy mecz ze stadionem; wynik dochodzi potem do tytułu i nie robi drugiego posta |
| I liga | https://ics.fixtur.es/v2/league/pierwsza-liga.ics | 142 | |
| Puchar Polski | https://ics.fixtur.es/v2/league/puchar-polski.ics | 3 | |
| Liga Mistrzów | https://ics.fixtur.es/v2/league/champions-league.ics | 36 | rundy, które są już rozlosowane |
| Liga Europy | https://ics.fixtur.es/v2/league/europa-league.ics | 36 | tak samo |
| Premier League | https://ics.fixtur.es/v2/league/premier-league.ics | 200 | |
| Bundesliga | https://ics.fixtur.es/v2/league/bundesliga.ics | 180 | |
| Serie A | https://ics.fixtur.es/v2/league/serie-a.ics | 220 | |
| La Liga | https://ics.fixtur.es/v2/league/primera-division.ics | 208 | |
| Jeden klub: Legia Warszawa | https://ics.fixtur.es/v2/legia-warschau.ics | 16 | liga, puchar i Europa razem |
| Formuła 1 | https://ics.fixtur.es/v2/league/formula-1.ics | 24 | wyścigi |
| MotoGP | https://ics.fixtur.es/v2/league/motogp.ics | 0 | wyścigów z 2027 roku jeszcze w nim nie było |
| Skoki narciarskie, Puchar Świata | https://data.fis-ski.com/services/public/icalendar-feed-fis-events.html?sectorcode=JP&categorycode=WC | 60 | z federacji narciarskiej: mężczyźni i kobiety, także kwalifikacje, z godzinami obu serii |
| Narciarstwo alpejskie, Puchar Świata | https://data.fis-ski.com/services/public/icalendar-feed-fis-events.html?sectorcode=AL&categorycode=WC | 52 | |
| Biegi narciarskie, Puchar Świata | https://data.fis-ski.com/services/public/icalendar-feed-fis-events.html?sectorcode=CC&categorycode=WC | 41 | |
| UFC | https://raw.githubusercontent.com/clarencechaan/ufc-cal/ics/UFC.ics | 10 | gale z kartą walk; otwarty projekt, który czyta ufc.com |
| League of Legends, LEC | https://zlypher.github.io/lol-events/cal/league-of-legends-lec.ical | 45 | robiony codziennie od nowa z PandaScore |

- **Inne kluby** na fixtur.es: nazwa z adresu strony klubu, `https://fixtur.es/en/team/lech-poznan` → `https://ics.fixtur.es/v2/lech-poznan.ics`. W Ekstraklasie: `cracovia-krakow`, `gks-katowice`, `gks-piast-gliwice`, `gornik-zabrze`, `jagiellonia-bialystok`, `korona-kielce`, `lech-poznan`, `legia-warschau`, `motor-lublin`, `pogon-szczecin`, `rakow-czestochowa`, `rks-radomiak-1`, `slask-wroclaw`, `widzew-lodz`, `wieczysta-krakow`, `wisla-krakow`, `wisla-plock`, `zaglebie-lubin`; reprezentacja to `pl`, Lechia Gdańsk `lechia-gdansk`.
- **Inne ligi** tamże: nazwa z adresu strony po `/en/`, wpisana po `league/`: `ligue-1`, `eredivisie`, `uefa-conference-league`, `nations-league`, `fa-cup`, `nba`, `nfl`; tenis to `atp-1000` i `wta-1000` (w styczniu puste). NBA miała przed sobą 725 meczów: lepiej z filtrem na jedną drużynę. Mecz, którego godzina nie jest jeszcze znana, stoi o pierwszej w nocy, aż ją dostanie.
- **Same skoki mężczyzn** bez kwalifikacji, 14 z 60: `"Filters": { "Include": ["Gender: Men"], "Exclude": [{ "title": "Qualification" }] }`. Inne sporty zimowe mają swój `sectorcode`: `NK` (kombinacja norweska), `SB` (snowboard), `FS` (narciarstwo dowolne).
- **Inne ligi LoL-a**: `league-of-legends-lck-champions-korea`, `-lpl-china`, `-lcs`, `-first-stand`, `-mid-invitational`, `-world-championship`, `-esports-world-cup`; zapełniają się, gdy zaczyna się sezon. Cała lista jest w [README projektu](https://github.com/zlypher/lol-events).

## Gry

| Kalendarz | Adres | Przed nami | O czym |
|---|---|---|---|
| Wyprzedaże i festiwale Steama | https://partner.steamgames.com/doc/marketing/upcoming_events | 14 | to nie `.ics`, tylko strona Valve dla twórców, którą XFeeder czyta jak kalendarz: post w tej sekundzie, w której wyprzedaż się zaczyna (od 9d189a0) |

Darmowe gry z Epica też zaczynają się o czasie: [free-stuff.md](free-stuff.md).

## Kosmos i niebo

| Kalendarz | Adres | Przed nami | O czym |
|---|---|---|---|
| Starty rakiet | https://space-calendar.lukekorth.com/feed.ics?c=launches | 14 | duże: z ludźmi na pokładzie, pierwsze loty, Starship; bez Starlinków. Z Launch Library, odświeżany co godzinę |
| Nocne niebo | https://space-calendar.lukekorth.com/feed.ics?c=moon-phases,meteor-showers,eclipses-solar,eclipses-lunar,solstices-equinoxes,comets&tz=Europe/Warsaw | 38 | pełnie i nowie, roje meteorów, zaćmienia, komety |
| Zorza dla szerokości geograficznej | https://space-calendar.lukekorth.com/feed.ics?c=aurora&lat=54&tz=Europe/Warsaw | 0 | przez większość dni pusty; ostrzeżenie od razu daje lista NOAA z [warnings.pl.md](warnings.pl.md) |
| Księżyc, planety, meteory | https://cantonbecker.com/astronomy-calendar/astrocal.ics | 143 | kwadry Księżyca i to, gdzie stoją planety |

Pierwsze trzy to [otwarty projekt](https://github.com/lkorth/space-calendar) bez reklam i kont; więcej słów do `c`: `oppositions`, `elongations`, `conjunctions`, `asteroids`, `occultations`, `history`, `milky-way` (z `lat`).

## Dni

| Kalendarz | Adres | Przed nami | O czym |
|---|---|---|---|
| Dni wolne w Polsce | https://www.thunderbird.net/media/caldata/autogen/PolishHolidays.ics | 13 | od Mozilli; `#before=1d&at=18:00` przypomina wieczorem dnia poprzedniego |
| Dni wolne w Anglii i Walii | https://www.gov.uk/bank-holidays/england-and-wales.ics | 23 | od rządu |
| Międzynarodowe dni ONZ | https://raw.githubusercontent.com/civilianEU/un-international-days/master/un-international-days.ics | 144 | po angielsku |

Dni wolne innych krajów są na [stronie Thunderbirda](https://www.thunderbird.net/en-US/calendar/holidays/). Kalendarza z niedzielami handlowymi nie udało się znaleźć; w 2027 roku jest ich osiem: 31 stycznia, 21 marca, 25 kwietnia, 27 czerwca, 29 sierpnia, 5, 12 i 19 grudnia.

## Programy

| Kalendarz | Adres | Przed nami | O czym |
|---|---|---|---|
| Koniec wsparcia: Ubuntu | https://endoflife.date/calendar/ubuntu.ics | 12 | inne programy po nazwie w adresie: `windows`, `python`, `nodejs`; EOL to koniec wsparcia, EOAS koniec nowych funkcji |
| Python | https://peps.python.org/release-schedule.ics | 27 | każda zaplanowana wersja |
| GNOME | https://release.gnome.org/calendar/schedule.ics | 19 | |
| KDE Plasma | https://plasma-schedule.kisaragi-hiu.com/plasma6.ics | 18 | wersje i zamrożenia, odczytane z wiki KDE przez program jednego z użytkowników |
| Projekt Rust | https://rust-lang.github.io/calendar/all.ics | 42 | otwarte spotkania; `compiler.ics` i inne dla jednego zespołu |
| Chaos Computer Club | https://events.ccc.de/calendar/events.ics | 2 | imprezy hakerów w Niemczech |

FOSDEM ma swoje wykłady w `https://fosdem.org/2027/schedule/ical`: 1087 w dwa dni, więc tylko z filtrem na salę albo słowo.

## Co zostało pominięte i czego nie dało się sprawdzić

- **Kalendarze Google** (`calendar.google.com`): `robots.txt` Google'a nie wpuszcza programów takich jak ten, który robił tę listę, więc żaden nie był tu otwierany. XFeeder przyjmuje ich adresy. Na przykład strona [nextspaceflight.com/calendar](https://nextspaceflight.com/calendar) podaje kalendarz ze wszystkimi startami, także Starlinków.
- **Twitch**: plan kanału jest kalendarzem, który nie wymaga klucza, `https://api.twitch.tv/helix/schedule/icalendar?broadcaster_id=NUMER` ([dokumentacja Twitcha](https://dev.twitch.tv/docs/api/reference/#get-channel-icalendar)). Z tego samego powodu nie był tu otwierany.
- **Własny kalendarz wydań Ubuntu** (`https://documentation.ubuntu.com/release-notes/calendar/ubuntu-releases.ics`) odpowiadał tej maszynie 429.
- `robots.txt` nie pozwala pobierać plików z calendarlabs.com, webcal.guru, smartcalendars.ai, officeholidays.com, premier z OpenCritic i better-f1-calendar; e-sport z Liquipedii (`ics.snwfdhmp.com`) nie odpowiadał.
- `space.floern.com/launch.ics`, podawany na wielu listach, od dawna się nie zmienia.
