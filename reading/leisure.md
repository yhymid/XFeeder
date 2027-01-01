# Free time: films, music, sport, cooking

[← Index](../README.md) · [Polski](leisure.pl.md)

Films, series, anime, music, sport, chess, board games and cooking, in English and Polish.

The other pages of this section: [Polish sites](polish.md) · [Technology](tech.md) · [Programming](programming.md) · [Games and deals](games-deals.md) · [Science and curiosities](curiosities.md) · [YouTube](youtube.md).

Checked **2027-01-01** with Beta f0459bc: 15 feeds, the `robots.txt` of each site first, then one of its entries as a finished Discord post.

- ⭐: worth starting with.
- **Posts**: how often the site writes, counted from the dates in its feed.
- **Channel**: channel settings that make the posts whole. `FullText` takes the text of the article's page where the feed has only a title or a sentence, `OgImage` its picture.
- A feed works in XFeeder with nothing else.

## Films and series

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | Letterboxd: Journal | https://letterboxd.com/journal/rss | 5 a week | — | Talks with directors and lists, by people who love films |
| ⭐ | Serialowa | https://www.serialowa.pl/feed/ | 10 a day | — | Series, in Polish: what comes, what ends, reviews; whole texts |
|  | What's on Netflix | https://www.whats-on-netflix.com/feed/ | 5 a day | — | What comes to Netflix and when, whole texts |

## Anime

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
|  | LiveChart: headlines | https://www.livechart.me/feeds/headlines | 5 a day | — | One line and a picture, with a link to where it was said (mostly X) |
| ⭐ | MyAnimeList | https://myanimelist.net/rss/news.xml | 4 a day | `FullText`, `OgImage` | News of anime and manga, longer |

## Music

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | Bandcamp Daily | https://daily.bandcamp.com/feed | 11 a week | `FullText` | Records nobody told you about, with something to hear |
|  | Stereogum | https://www.stereogum.com/feed/ | 5 a day | `FullText` | New songs and albums |

## Sport and chess

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | The Race | https://www.the-race.com/rss/ | 2 a day | — | Formula 1, explained; whole texts |
| ⭐ | Bikepacking | https://bikepacking.com/feed/ | 3 a day | `FullText` | Bikes, bags and long rides, with great photographs |
|  | Weszło | https://weszlo.com/feed/ | 16 a day | — | Polish football and other sports, in Polish, whole texts |
|  | Lichess | https://lichess.org/feed.atom | 10 a week | — | Tournaments and news of the free chess server; no pictures |

## Board games and cooking

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | Games Fanatic | https://www.gamesfanatic.pl/feed/ | 4 a week | `FullText`, `OgImage` | Board games, in Polish: long reviews |
|  | Shut Up & Sit Down | https://www.shutupandsitdown.com/feed/ | 2 a month | — | Board games with a sense of humour |
| ⭐ | Kwestia Smaku | https://www.kwestiasmaku.com/blog-kulinarny/feed | 3 a week | — | Recipes that work, in Polish |
|  | Budget Bytes | https://www.budgetbytes.com/feed/ | 5 a week | — | Good food for little money, whole recipes |

## Notes

- **MyAnimeList** has the first 500 characters in its feed; with `FullText` a post has the whole news (Beta of 2027-01-01 or newer).
- **Letterboxd** shows programs only the beginning of a text, so a post is a sentence and a photograph; the rest is behind "Open".
- **Netflix, Disney+ and the others** have no feeds of their own. A word of the title you wait for can be caught in any feed: [alerts.md](../alerts.md).

## Ready to paste: the ⭐ ones

The webhook addresses go into `.env`; leave out a channel you do not want.

```json
{
  "channels": {
    "films": {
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
    "music": {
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
    "table": {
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

## Checked and left out

| Site | Why (2027-01-01) |
|---|---|
| Chess.com | the feed's address answers, but has no entries |
| Anime News Network, naEKRANIE | their `robots.txt` does not want programs |
| Dexerto | 18 posts a day, mostly gossip |
| ShareWareOnSale | a feed without entries |
