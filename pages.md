# Pages of news without a feed

[← Index](README.md) · [Polski](pages.pl.md)

Checked on **2026-12-26** with plain public GET requests; before each page its `robots.txt`. These pages have no feed. XFeeder (branch `Beta`, since 960c03f) reads them by their links: the address of the page in `RSS` is enough, no selectors and no key. How that works, and what is news and what is not: [docs/pages.md](https://github.com/yhymid/XFeeder/blob/Beta/docs/pages.md).

- **Entries**: how many the page shows at once, and how many of them have a day.
- `#links` at the end of an address: read the links at once, without a search for a feed at the first check.
- The day, a picture and the first lines that the list does not have come from the page of a new article (since Beta 2b1e3d2); `"FullText": true` adds the whole article.

## Games

| Game | Address | Entries | Newest | About |
|---|---|---|---|---|
| Cyberpunk 2077 | https://www.cyberpunk.net/en/news/ | 17, all with a day | 2026-12-20 | updates and patch notes, the series, contests; in Polish `/pl/news` |
| The Witcher 3 and 4 | https://www.thewitcher.com/en/news#links | 12, all with a day (looked at in Polish, `/pl/news`) | 2026-12-20 | updates of the Remaster, news of the fourth part |
| Wild Rift | https://wildrift.leagueoflegends.com/en-us/news/#links | 7, all with a day (looked at in Polish, `/pl-pl/news/`) | 2026-12-23 | patch notes |
| ARC Raiders | https://arcraiders.com/news | 12, all with a day | 2026-12-22 | shop, updates; the patch notes are on Steam 1808500, too |
| Marvel Rivals | https://www.marvelrivals.com/news/ | 9, all with a day | 2026-12-23 | patch notes, tournaments; on Steam 2767030, too |
| Supercell (Brawl Stars, Clash Royale, Clash of Clans) | https://supercell.com/en/news/ | 6, all with a day | 2026-12-10 | the company and its engine; new versions of the games: [android.md](android.md) |
| VALORANT esports | https://www.vlr.gg/news | 30, all with a day | 2026-12-25 | results, transfers, teams |
| Nintendo: What's New | https://www.nintendo.com/us/whatsnew/ | 30, without days | — | news of the Switch, sales, demos |

## Artificial intelligence

| Source | Address | Entries | Newest | About |
|---|---|---|---|---|
| Anthropic | https://www.anthropic.com/news | 24, all with a day | 2026-12-21 | new Claude models, research, announcements |
| Cohere | https://cohere.com/blog | 20, all with a day | 2026-12-23 | models and tools for companies |
| Artificial Analysis | https://artificialanalysis.ai/articles | 12, all with a day | 2026-12-24 | comparisons of new models; the address alone is enough, the `HtmlLists` entry of [ai.md](ai.md) is no longer needed |

## In Polish

| Source | Address | Entries | About |
|---|---|---|---|
| pulsar (Polityka) | https://www.projektpulsar.pl/ | 60, 5 of them with a day | science: articles and a podcast |

## Live on Twitch

Twitch has no feeds, but the page of a channel says when it is live (since Beta 931788e): one post when a broadcast begins, with its title, the category and a still. `#list` behind the address gives the last videos instead. Checked on 2026-12-26, robots.txt allows the pages of channels.

| Channel | Address | About |
|---|---|---|
| Riot Games | https://www.twitch.tv/riotgames | LoL Esports |
| VALORANT | https://www.twitch.tv/valorant | the game's own channel, VCT |
| ESL Counter-Strike | https://www.twitch.tv/eslcs | IEM and Pro League; reruns nearly all the time |
| Games Done Quick | https://www.twitch.tv/gamesdonequick | speedruns, AGDQ in January and SGDQ in summer |
| The Game Awards | https://www.twitch.tv/thegameawards | the show in December |
| Xbox | https://www.twitch.tv/xbox | showcases |
| PlayStation | https://www.twitch.tv/playstation | State of Play |

## To copy

```json
{
  "channels": {
    "Games": {
      "Webhook": "${DISCORD_WEBHOOK_GAMES}",
      "TimeChecker": 30,
      "OgImage": true,
      "RSS": [
        "https://www.cyberpunk.net/en/news/",
        "https://arcraiders.com/news",
        "https://www.marvelrivals.com/news/"
      ]
    }
  }
}
```

The pages are larger than feeds (Anthropic 350 KB, Wild Rift 480 KB) and write a few times a day at most: `TimeChecker` 30 is often enough.

## Not readable

| Page | What was found on 2026-12-26 |
|---|---|
| Runway (`runwayml.com/news`), Midjourney (`midjourney.com/updates`) | drawn by a script, no list in the HTML |
| FACEIT, Culture.pl | answer 403 to programs |
| Call of Duty | does not answer a cloud machine; `HtmlLists` in [games/publishers.md](games/publishers.md) |
