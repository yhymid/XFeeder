# Calendars: a post when something begins

[← Index](README.md) · [Polski](calendars.pl.md)

Checked **2027-01-01** with plain public GET requests, each site's `robots.txt` first, and read with XFeeder's preview. A calendar is an address that ends in `.ics` or `.ical`, or begins with `webcal://`. XFeeder (branch `Beta`, since 529497e) takes it in `RSS`: one post for each event, a second or two after it begins. How it works: [docs/calendars.md](https://github.com/yhymid/XFeeder/blob/Beta/docs/calendars.md).

- **Earlier**: `#before=1h` at the end of the address (`30m`, `1d`, several with commas: `#before=1d,1h,0`).
- **When somebody adds an event**: `#new`.
- **Whole days** (days off, releases) have no hour: their post comes at 8:00, `#at=07:30` changes that.
- **Ahead**: so many events each calendar had before it on that day.

```json
{
  "Webhook": "${DISCORD_WEBHOOK_SPORT}",
  "RSS": ["https://ics.fixtur.es/v2/league/ekstraklasa.ics#before=1h"],
  "Filters": { "Include": ["Legia", "Lech"], "Fields": ["title"] }
}
```

## Sport

| Calendar | Address | Ahead | About |
|---|---|---|---|
| Ekstraklasa | https://ics.fixtur.es/v2/league/ekstraklasa.ics | 144 | every match, with the stadium; the score is added to the title later, which makes no second post |
| I liga | https://ics.fixtur.es/v2/league/pierwsza-liga.ics | 142 | the second division of Poland |
| Puchar Polski | https://ics.fixtur.es/v2/league/puchar-polski.ics | 3 | the Polish cup |
| Champions League | https://ics.fixtur.es/v2/league/champions-league.ics | 36 | the rounds that are drawn |
| Europa League | https://ics.fixtur.es/v2/league/europa-league.ics | 36 | the same |
| Premier League | https://ics.fixtur.es/v2/league/premier-league.ics | 200 | |
| Bundesliga | https://ics.fixtur.es/v2/league/bundesliga.ics | 180 | |
| Serie A | https://ics.fixtur.es/v2/league/serie-a.ics | 220 | |
| La Liga | https://ics.fixtur.es/v2/league/primera-division.ics | 208 | |
| One club: Legia Warszawa | https://ics.fixtur.es/v2/legia-warschau.ics | 16 | league, cup and Europe together |
| Formula 1 | https://ics.fixtur.es/v2/league/formula-1.ics | 24 | the races |
| MotoGP | https://ics.fixtur.es/v2/league/motogp.ics | 0 | the races of 2027 were not in it yet |
| Ski jumping, World Cup | https://data.fis-ski.com/services/public/icalendar-feed-fis-events.html?sectorcode=JP&categorycode=WC | 60 | from the ski federation: men and women, qualifications too, with the hours of both rounds |
| Alpine skiing, World Cup | https://data.fis-ski.com/services/public/icalendar-feed-fis-events.html?sectorcode=AL&categorycode=WC | 52 | |
| Cross-country skiing, World Cup | https://data.fis-ski.com/services/public/icalendar-feed-fis-events.html?sectorcode=CC&categorycode=WC | 41 | |
| UFC | https://raw.githubusercontent.com/clarencechaan/ufc-cal/ics/UFC.ics | 10 | the fight nights, with the card of the evening; an open project that reads ufc.com |
| League of Legends, LEC | https://zlypher.github.io/lol-events/cal/league-of-legends-lec.ical | 45 | made anew every day from PandaScore |

- **Other clubs** at fixtur.es: the name from the address of the club's page, `https://fixtur.es/en/team/lech-poznan` → `https://ics.fixtur.es/v2/lech-poznan.ics`. In the Ekstraklasa: `cracovia-krakow`, `gks-katowice`, `gks-piast-gliwice`, `gornik-zabrze`, `jagiellonia-bialystok`, `korona-kielce`, `lech-poznan`, `legia-warschau`, `motor-lublin`, `pogon-szczecin`, `rakow-czestochowa`, `rks-radomiak-1`, `slask-wroclaw`, `widzew-lodz`, `wieczysta-krakow`, `wisla-krakow`, `wisla-plock`, `zaglebie-lubin`; the national team is `pl`.
- **Other leagues** there: the name from the address of its page after `/en/`, put after `league/`: `ligue-1`, `eredivisie`, `uefa-conference-league`, `nations-league`, `fa-cup`, `nba`, `nfl`; tennis is `atp-1000` and `wta-1000` (empty in January). The NBA had 725 games ahead: better with a filter for one team. A match whose hour is not known yet stands at one in the morning until it is.
- **Only the men's jumps** without the qualifications, 14 of the 60: `"Filters": { "Include": ["Gender: Men"], "Exclude": [{ "title": "Qualification" }] }`. Other winter sports have their `sectorcode`: `NK` (Nordic combined), `SB` (snowboard), `FS` (freestyle).
- **Other leagues of LoL**: `league-of-legends-lck-champions-korea`, `-lpl-china`, `-lcs`, `-first-stand`, `-mid-invitational`, `-world-championship`, `-esports-world-cup`; they fill up when the season begins. The whole list is in the [README of the project](https://github.com/zlypher/lol-events).

## Games

| Calendar | Address | Ahead | About |
|---|---|---|---|
| Steam's sales and fests | https://partner.steamgames.com/doc/marketing/upcoming_events | 14 | no `.ics`, but Valve's own page for developers, which XFeeder reads like a calendar: a post in the second a sale begins (since 9d189a0) |

Epic's free games begin on time as well: [free-stuff.md](free-stuff.md).

## Space and the sky

| Calendar | Address | Ahead | About |
|---|---|---|---|
| Rocket launches | https://space-calendar.lukekorth.com/feed.ics?c=launches | 14 | the big ones, with people on board, first flights, Starship; no Starlink. From Launch Library, made anew every hour |
| Night sky | https://space-calendar.lukekorth.com/feed.ics?c=moon-phases,meteor-showers,eclipses-solar,eclipses-lunar,solstices-equinoxes,comets&tz=Europe/Warsaw | 38 | full and new moons, meteor showers, eclipses, comets |
| Aurora for a latitude | https://space-calendar.lukekorth.com/feed.ics?c=aurora&lat=54&tz=Europe/Warsaw | 0 | empty on most days; for a warning at once take NOAA's list in [warnings.md](warnings.md) |
| Moon, planets, meteors | https://cantonbecker.com/astronomy-calendar/astrocal.ics | 143 | the quarters of the moon and where the planets stand |

The first three are an [open project](https://github.com/lkorth/space-calendar) without ads and accounts; more words for `c`: `oppositions`, `elongations`, `conjunctions`, `asteroids`, `occultations`, `history`, `milky-way` (with `lat`).

## Days

| Calendar | Address | Ahead | About |
|---|---|---|---|
| Days off in Poland | https://www.thunderbird.net/media/caldata/autogen/PolishHolidays.ics | 13 | from Mozilla; `#before=1d&at=18:00` reminds you the evening before |
| Bank holidays in England and Wales | https://www.gov.uk/bank-holidays/england-and-wales.ics | 23 | from the government |
| International days of the UN | https://raw.githubusercontent.com/civilianEU/un-international-days/master/un-international-days.ics | 144 | |

Those of other countries are on [Thunderbird's page](https://www.thunderbird.net/en-US/calendar/holidays/).

## Programs

| Calendar | Address | Ahead | About |
|---|---|---|---|
| End of support: Ubuntu | https://endoflife.date/calendar/ubuntu.ics | 12 | any other program by its name in the address: `windows`, `python`, `nodejs`; EOL is the end of support, EOAS that of new functions |
| Python | https://peps.python.org/release-schedule.ics | 27 | every planned version |
| GNOME | https://release.gnome.org/calendar/schedule.ics | 19 | |
| KDE Plasma | https://plasma-schedule.kisaragi-hiu.com/plasma6.ics | 18 | versions and freezes, read from KDE's wiki by a program of one of its users |
| The Rust project | https://rust-lang.github.io/calendar/all.ics | 42 | its open meetings; `compiler.ics` and others for one team |
| Chaos Computer Club | https://events.ccc.de/calendar/events.ics | 2 | events of hackers in Germany |

FOSDEM has its talks in `https://fosdem.org/2027/schedule/ical`: 1,087 of them in two days, so only with a filter for a room or a word.

## What was left out, and what could not be tried

- **Google calendars** (`calendar.google.com`): Google's `robots.txt` keeps programs such as the one that made this list away, so none was opened here. XFeeder takes their addresses. For example the page [nextspaceflight.com/calendar](https://nextspaceflight.com/calendar) gives one with every launch, Starlink too.
- **Twitch**: the plan of a channel is a calendar that needs no key, `https://api.twitch.tv/helix/schedule/icalendar?broadcaster_id=NUMBER` ([Twitch's documentation](https://dev.twitch.tv/docs/api/reference/#get-channel-icalendar)). Not opened here for the same reason.
- **Ubuntu's own release calendar** (`https://documentation.ubuntu.com/release-notes/calendar/ubuntu-releases.ics`) answered 429 to this machine.
- `robots.txt` says no to the files of calendarlabs.com, webcal.guru, smartcalendars.ai, officeholidays.com, OpenCritic's releases and better-f1-calendar; esports from Liquipedia (`ics.snwfdhmp.com`) did not answer.
- `space.floern.com/launch.ics`, which many lists name, has not changed for a long time.
