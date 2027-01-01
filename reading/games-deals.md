# Game news, deals and bundles

[← Index](../README.md) · [Polski](games-deals.pl.md)

Game news, bundles and price drops. Free games of the shops themselves (Epic, Steam, GOG, Game Pass) are on [free-stuff.md](../free-stuff.md), patch notes on [games/](../games/steam.md).

The other pages of this section: [Polish sites](polish.md) · [Technology](tech.md) · [Programming](programming.md) · [Science and curiosities](curiosities.md) · [YouTube](youtube.md) · [Free time](leisure.md).

Checked **2026-12-23** with Beta 9dd0a9d: 19 feeds, two entries of each went all the way to the finished Discord post (sent to a stand-in for Discord). On **2027-01-01** 1 more was added, looked at as a post of Beta f0459bc.

- ⭐: worth starting with.
- **Posts**: how often the site wrote in the last four weeks (or in the time its feed covers).
- **Channel**: channel settings that make the posts whole. `FullText` takes the text of the article's page where the feed has only a title, a sentence or the beginning of the article ("[…]"), `OgImage` its picture. Both leave entries alone that have their own, so they can be on for a whole channel.
- A feed works in XFeeder with nothing else, unless a note under the tables says so.

## Game news

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | Digital Foundry | https://www.digitalfoundry.net/feeds/latest | 2 a day | — | How games run and look, measured |
| ⭐ | Rock Paper Shotgun | https://www.rockpapershotgun.com/feed | 7 a day | — | PC games, with character |
| ⭐ | Time Extension | https://www.timeextension.com/feeds/latest | 7 a day | — | Retro games and their history |
| ⭐ | Game File | https://www.gamefile.news/feed | 3 a week | — | The industry, by an experienced reporter (part is paid) |
| ⭐ | Read Only Memo | https://readonlymemo.com/rss/ | 2 a month | — | Emulation: the people who keep old games alive, by Wes Fenlon |
|  | Aftermath | https://aftermath.site/rss/ | 2 a day | — | Games and work, by independent journalists |
|  | PC Gamer | https://www.pcgamer.com/rss/ | 18 a day | — | News and guides, many posts |
|  | Eurogamer | https://www.eurogamer.net/feed | 7 a day | `FullText` | News, reviews |
|  | Ars Technica: games | https://feeds.arstechnica.com/arstechnica/gaming | 2 a week | — | Few posts, long texts |

## Bundles and discounts on games

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | Indie Game Bundles | https://www.indiegamebundles.com/feed/ | 2 a day | `FullText`, `OgImage` | Every new bundle and most giveaways |
| ⭐ | GG.deals: news | https://gg.deals/news/feed/ | 19 a day | — | Free games, bundles, sales, with the price history on the site |
| ⭐ | Humble Bundle: all bundles | https://www.humblebundle.com/bundles | 1 a day | — | Games, books and software (57 on 2026-12-25), straight from the shop; a page, see below |
|  | HotUKDeals: gaming | https://www.hotukdeals.com/rss/tag/gaming | 250 a day | `FullText` | Games and hardware in British shops |
|  | Pepper: games | https://www.pepper.pl/rss/grupa/gry | 70 a day | `FullText` | The same community in Poland |
|  | Pepper: Steam | https://www.pepper.pl/rss/grupa/steam | 18 a day | `FullText` | Only what is for Steam (in Polish) |

**Humble Bundle** has no feed, but its page of bundles is a list of cards, which `Settings.HtmlLists` reads (looked at on 2026-12-25, 918 KB; its robots.txt allows the page):

```json
{ "Settings": { "HtmlLists": {
    "https://www.humblebundle.com/bundles": {
      "itemSelector": "[data-testid='product-card']",
      "titleSelector": "[data-testid='product-card-footer'] a[data-testid='product-link']",
      "linkSelector": "a[data-testid='product-link']",
      "imageSelector": "[data-testid='product-thumbnail'] img",
      "contentSelector": "[data-testid='bundle-hover']"
    }
} } }
```

A post has the name, what is in the bundle, how many things and what they are worth. The cards have no date, so the date of a post is that of the check.

## Deals on everything

| | Source | Feed | Posts | Channel | About |
|---|---|---|---|---|---|
| ⭐ | Pepper: hot (PL) | https://www.pepper.pl/rss/gor%C4%85ce | 180 a day | `FullText` | Poland |
|  | mydealz: hot (DE) | https://www.mydealz.de/rss/trending | 220 a day | `FullText` | Germany |
|  | HotUKDeals: hot (UK) | https://www.hotukdeals.com/rss/trending | 210 a day | `FullText` | Great Britain |
|  | Dealabs: hot (FR) | https://www.dealabs.com/rss/tendance | 190 a day | `FullText` | France |
|  | Slickdeals: front page (US) | https://slickdeals.net/newsearch.php?mode=frontpage&searcharea=deals&searchin=first&rss=1 | 140 a day | — | The United States |
|  | 9to5Toys (US) | https://9to5toys.com/feed/ | 30 a day | — | Electronics and Apple, many posts |

## Only the really hot deals

Pepper, mydealz, HotUKDeals and Dealabs run on the same software: `/rss/hot` has 180 to 220 deals a day with their temperature in the title, and a filter keeps the best. A deal below it is not lost: it is posted when it gets that far, as long as it is among the feed's last 30 (two to three hours; hence `TimeChecker` 10).

```json
{ "RSS": ["https://www.pepper.pl/rss/gor%C4%85ce"], "TimeChecker": 10,
  "Filters": { "Include": ["/^(?:[4-9]\\d\\d|\\d{4,})°/"], "Fields": ["title"] },
  "FullText": true }
```

**The whole deal in the post** (Beta since 2026-12-25): with `FullText` XFeeder reads the page of each deal. The feed stops after 130 characters; the post then has the whole text, the code, the price with the next best one and the discount against it, until when, and what the delivery costs. One page for each deal that is posted.

Highest temperatures at one moment of 22.12.2026: Pepper 489°, mydealz 385°, Dealabs 363°, HotUKDeals 195°, so each needs its own number.

## Notes

- Shops' own free games come without news sites: [free-stuff.md](../free-stuff.md).
- **GG.deals**: the feed is open, the pages ask for proof of being human, so `FullText` gets nothing there.
- Links of Slickdeals and 9to5Toys lead through the site's own counter; XFeeder leaves them as they are.

## Ready to paste: the ⭐ ones

The webhook addresses go into `.env`; leave out a channel you do not want.

```json
{
  "channels": {
    "game-news": {
      "Webhook": "${DISCORD_WEBHOOK_GAME_NEWS}",
      "RSS": [
        "https://www.digitalfoundry.net/feeds/latest",
        "https://www.rockpapershotgun.com/feed",
        "https://www.timeextension.com/feeds/latest",
        "https://www.gamefile.news/feed",
        "https://readonlymemo.com/rss/"
      ]
    },
    "bundles": {
      "Webhook": "${DISCORD_WEBHOOK_BUNDLES}",
      "RSS": [
        "https://www.indiegamebundles.com/feed/",
        "https://gg.deals/news/feed/"
      ],
      "FullText": true,
      "OgImage": true
    },
    "deals-hot": {
      "Webhook": "${DISCORD_WEBHOOK_DEALS}",
      "RSS": [
        "https://www.pepper.pl/rss/gor%C4%85ce"
      ],
      "TimeChecker": 10,
      "Filters": {
        "Include": [
          "/^(?:[4-9]\\d\\d|\\d{4,})°/"
        ],
        "Fields": [
          "title"
        ]
      },
      "FullText": true
    }
  }
}
```

How many posts that is: Game news: about 17 a day, Bundles and discounts on games: about 20 a day.

## Checked and left out

| Site | Why (2026-12-23) |
|---|---|
| itch.io (sales, featured) | challenge (403) from a cloud machine |
| Humble Bundle blog | no new posts since August; the bundles are on the shop's own page (above) |
| Fanatical, camelcamelcamel | no feed, 403; Fanatical's API blocks programs (2026-12-25) |
| r/GameDeals | Reddit has no feeds without signing in |
