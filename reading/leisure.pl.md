# Czas wolny: filmy, muzyka, sport, kuchnia

[← Spis](../README.pl.md) · [English](leisure.md)

Filmy, seriale, anime, muzyka, sport, szachy, planszówki i kuchnia, po polsku i po angielsku.

Inne strony tego działu: [Polskie strony](polish.pl.md) · [Technologia](tech.pl.md) · [Programowanie](programming.pl.md) · [Gry i przeceny](games-deals.pl.md) · [Nauka i ciekawostki](curiosities.pl.md) · [YouTube](youtube.pl.md).

Sprawdzone **1.01.2027** wersją Beta f0459bc: 15 feedów, najpierw `robots.txt` każdej strony, potem jeden jej wpis jako gotowy post Discorda.

- ⭐: od tych warto zacząć.
- **Wpisy**: jak często strona pisze, policzone z dat w jej feedzie.
- **Kanał**: ustawienia kanału, z którymi posty są całe. `FullText` bierze tekst ze strony artykułu, gdy feed ma sam tytuł albo jedno zdanie, a `OgImage` jej obrazek.
- Feed działa w XFeederze bez niczego więcej.

## Filmy i seriale

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | Letterboxd: Journal | https://letterboxd.com/journal/rss | 5 w tygodniu | — | Rozmowy z reżyserami i listy, piszą ludzie, którzy kochają kino |
| ⭐ | Serialowa | https://www.serialowa.pl/feed/ | 10 dziennie | — | Seriale po polsku: co wchodzi, co się kończy, recenzje; całe teksty |
|  | What's on Netflix | https://www.whats-on-netflix.com/feed/ | 5 dziennie | — | Co i kiedy wchodzi na Netfliksa, całe teksty |

## Anime

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
|  | LiveChart: headlines | https://www.livechart.me/feeds/headlines | 5 dziennie | — | Jedno zdanie i obrazek, z linkiem do źródła (najczęściej X) |
| ⭐ | MyAnimeList | https://myanimelist.net/rss/news.xml | 4 dziennie | `FullText`, `OgImage` | Wieści o anime i mandze, dłuższe |

## Muzyka

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | Bandcamp Daily | https://daily.bandcamp.com/feed | 11 w tygodniu | `FullText` | Płyty, o których nikt ci nie powiedział, i jest czego posłuchać |
|  | Stereogum | https://www.stereogum.com/feed/ | 5 dziennie | `FullText` | Nowe piosenki i płyty |

## Sport i szachy

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | The Race | https://www.the-race.com/rss/ | 2 dziennie | — | Formuła 1, z wyjaśnieniem dlaczego; całe teksty |
| ⭐ | Bikepacking | https://bikepacking.com/feed/ | 3 dziennie | `FullText` | Rowery, sakwy i długie trasy, ze świetnymi zdjęciami |
|  | Weszło | https://weszlo.com/feed/ | 16 dziennie | — | Polska piłka i inne sporty, całe teksty |
|  | Lichess | https://lichess.org/feed.atom | 10 w tygodniu | — | Turnieje i nowości darmowego serwera szachowego; bez obrazków |

## Planszówki i kuchnia

| | Źródło | Feed | Wpisy | Kanał | O czym |
|---|---|---|---|---|---|
| ⭐ | Games Fanatic | https://www.gamesfanatic.pl/feed/ | 4 w tygodniu | `FullText`, `OgImage` | Gry planszowe po polsku: długie recenzje |
|  | Shut Up & Sit Down | https://www.shutupandsitdown.com/feed/ | 2 w miesiącu | — | Gry planszowe z humorem |
| ⭐ | Kwestia Smaku | https://www.kwestiasmaku.com/blog-kulinarny/feed | 3 w tygodniu | — | Przepisy, które się udają, po polsku |
|  | Budget Bytes | https://www.budgetbytes.com/feed/ | 5 w tygodniu | — | Dobre jedzenie za małe pieniądze, całe przepisy |

## Uwagi

- **MyAnimeList** daje w feedzie pierwsze 500 znaków; z `FullText` post ma cały news (Beta z 1.01.2027 albo nowsza).
- **Letterboxd** pokazuje programom tylko zapowiedź tekstu, więc post to zdanie i zdjęcie; reszta jest pod „Otwórz”.
- **Netflix, Disney+ i inni** nie mają własnych feedów. Słowo z tytułu, na który czekasz, możesz złapać w każdym feedzie: [alerts.pl.md](../alerts.pl.md).

## Gotowe do wklejenia: te z ⭐

Adresy webhooków trafiają do `.env`; kanał, którego nie chcesz, usuń.

```json
{
  "channels": {
    "filmy": {
      "Webhook": "${DISCORD_WEBHOOK_FILMS}",
      "RSS": [
        "https://letterboxd.com/journal/rss",
        "https://www.serialowa.pl/feed/"
      ]
    },
    "anime": {
      "Webhook": "${DISCORD_WEBHOOK_ANIME}",
      "RSS": [
        "https://myanimelist.net/rss/news.xml"
      ],
      "FullText": true,
      "OgImage": true
    },
    "muzyka": {
      "Webhook": "${DISCORD_WEBHOOK_MUSIC}",
      "RSS": [
        "https://daily.bandcamp.com/feed"
      ],
      "FullText": true
    },
    "sport": {
      "Webhook": "${DISCORD_WEBHOOK_SPORT}",
      "RSS": [
        "https://www.the-race.com/rss/",
        "https://bikepacking.com/feed/"
      ],
      "FullText": true
    },
    "stol": {
      "Webhook": "${DISCORD_WEBHOOK_TABLE}",
      "RSS": [
        "https://www.gamesfanatic.pl/feed/",
        "https://www.kwestiasmaku.com/blog-kulinarny/feed"
      ],
      "FullText": true,
      "OgImage": true
    }
  }
}
```

## Sprawdzone i pominięte

| Strona | Dlaczego (1.01.2027) |
|---|---|
| Chess.com | adres feedu odpowiada, ale nie ma w nim wpisów |
| Anime News Network, naEKRANIE | ich `robots.txt` nie chce programów |
| Dexerto | 18 postów dziennie, głównie plotki |
| ShareWareOnSale | feed bez wpisów |
