# XFeeder sources: where game, driver and app updates come from, and what is worth reading

**English** · [Polski](README.pl.md)

This branch holds **no bot code**. It is a sorted database of links for following updates: patch notes, driver releases, free games, engine and AI tool changelogs, and, since December 2026, sites worth reading. Each entry says where the data comes from, in what format, how to filter it, and whether it worked when it was last checked.

The code of the bot is on the [`main`](https://github.com/yhymid/XFeeder/tree/main) and [`Beta`](https://github.com/yhymid/XFeeder/tree/Beta) branches.

## Contents

| File | What is inside | Entries |
|---|---|---|
| [games/steam.md](games/steam.md) | PC games on Steam: how Steam's three sources work, how to tell patches from news, images, and every game with a checked AppID | 203 games |
| [games/publishers.md](games/publishers.md) | Games outside Steam, or with a better source than Steam: Riot, Blizzard, Mojang, HoYoverse, EA, Ubisoft, Activision, Epic, Bungie, Jagex, GGG, Wargaming, Square Enix and others | 49 games |
| [games/polish.md](games/polish.md) | Which games have their news in Polish: on Steam and in the publishers' own lists, with the addresses | 49 games on Steam, 31 lists |
| [free-stuff.md](free-stuff.md) | Free games: Epic, Steam (free to keep and free weekends), GOG, Xbox PC Game Pass (added / coming / leaving / EA Play), GamerPower for other stores | 4 stores + GamerPower |
| [status.md](status.md) | Is it down? Outages and maintenance: Riot, PlayStation, Xbox, Nintendo, and 33 services with a Statuspage (Epic, Discord, Twitch, GitHub, OpenAI, …) | 37 services |
| [warnings.md](warnings.md) | Warnings of weather, rivers and other dangers: Poland by county (IMGW, RSO), 39 countries by region (MeteoAlarm), earthquakes, the aurora | 46 lists |
| [calendars.md](calendars.md) | Calendars: a post when something begins. Football leagues and clubs, Formula 1, ski jumping, UFC, League of Legends, rocket launches, the night sky, sales on Steam, days off, releases of programs | 31 calendars |
| [json-apis.md](json-apis.md) | APIs without a feed: ProtonDB, anti-cheats on Linux, Hacker News by word, launches into space, NBP, the air, prices on GOG, new laws in Poland | 9 APIs |
| [drivers.md](drivers.md) | NVIDIA Game Ready / Studio / Linux, AMD Radeon and chipset, Intel Arc and Arc Pro, Mesa | 9 sources |
| [ai.md](ai.md) | Claude, ChatGPT / OpenAI, Gemini, GitHub Copilot, Cursor, Ollama, OpenClaw, Grok, Artificial Analysis | 17 sources |
| [game-dev.md](game-dev.md) | Unreal Engine, Unity, Roblox, Blender, OBS Studio, Godot (4.x / 3.x, stable / pre-release), s&box | 7 tools |
| [software.md](software.md) | New versions of programs, packages, AI models and mods: Arch Linux, AUR, Flathub, npm, crates.io, PyPI, endoflife.date, Hugging Face, Firefox add-ons, Modrinth, GameBanana, Open VSX, App Store, Steam Workshop | 102 addresses |
| [android.md](android.md) | Android apps: where a new version, a beta and an alpha come first. Google Play, Discord's and Chrome's own lists, Uptodown, APKMirror and others compared, with the hours | 80 addresses |
| [prices.md](prices.md) | Prices, ads, flats, jobs, events: pages without a feed that XFeeder reads by what they tell search engines. Skąpiec, Morele, PlayStation Store, Xbox, GOG, OLX, Allegro Lokalnie, Gratka, eBilet and others | 30 addresses |
| [pages.md](pages.md) | Pages of news without a feed that XFeeder reads by their links: Cyberpunk 2077, The Witcher, Wild Rift, ARC Raiders, Marvel Rivals, Anthropic and others; and channels on Twitch, for a post when they go live | 12 pages, 7 channels |
| [alerts.md](alerts.md) | A word in any of your feeds: ready filters for what has no feed of its own, counted over 19,451 entries | 8 alerts |
| [speed.md](speed.md) | How soon a feed shows an article: measured with 1,200 articles, from "at once" to over an hour late, and at which minutes sites publish | 50 feeds |
| [tracked.md](tracked.md) | What XFeeder tracks in production: Polish news, free games, repos, YouTube, Steam (with SteamDB) | 49 feeds |
| [reading/polish.md](reading/polish.md) | Sites in Polish: security, technology, games, deals, science, curiosities | 71 feeds |
| [reading/tech.md](reading/tech.md) | Technology news, Linux and the Steam Deck, hardware, phones, security, self-hosting | 76 feeds |
| [reading/programming.md](reading/programming.md) | Rust, software engineering, AI, making games, the web | 72 feeds |
| [reading/games-deals.md](reading/games-deals.md) | Game news, bundles, price drops, and how to get only the really hot deals | 21 feeds |
| [reading/curiosities.md](reading/curiosities.md) | Science, space, history, art and oddities | 47 feeds |
| [reading/leisure.md](reading/leisure.md) | Free time: films, series, anime, music, sport, chess, board games, cooking, in English and Polish | 15 feeds |
| [reading/youtube.md](reading/youtube.md) | YouTube channels, in Polish and English | 46 channels |
| [index.md](index.md) | All games, tools, drivers and stores, A–Z, with whether XFeeder can read them today (tested 2026-11-23) | 298 rows |
| [notes/feed-quirks.md](notes/feed-quirks.md) | Odd behaviour found in real feeds (formats, dates, blocking, polling limits) | — |

## Rules for this database

1. **Official sources first.** The publisher's own feed, API or page always comes before anything else. Community feeds can disappear at any time, so they are listed only as a fallback and marked as such.
2. **Every link was opened.** A row shows the HTTP status it got and the date it was checked. Unchecked guesses are marked ❓ or "not tested".
3. **No data copied from other bots.** Similar Discord bots exist; nothing here comes from their sites, catalogs, texts or icons. Every source is the publisher's own.
4. **Only public GET requests.** No logins, no API keys, no private APIs, no bypassing of paywalls.

## Legend

| Mark | Meaning |
|---|---|
| ✅ 200 | opened on the check date and returned what is described |
| ⚠️ | works, but fragile (format changes often, or the data is incomplete) |
| ❌ | no usable official source, or blocked |
| ❓ | not researched yet |
| ↪ | redirect: follow it and use the new address |
| **RSS / Atom** | XFeeder can read it today. At most a `Filters` entry is needed. |
| JSON / NEXT / HTML / MD | needs an adapter in XFeeder (planned; [index.md](index.md) shows which ones it reads already): plain JSON, JSON inside `__NEXT_DATA__`, a server-rendered HTML list, or a Markdown changelog |

## Using a link with XFeeder today

Any row marked **RSS** or **Atom** goes straight into a channel's feed list in `config.json`, with a filter when the row names one:

```json
{
  "Webhook": "${DISCORD_WEBHOOK_MAIN}",
  "RSS": ["https://github.com/ollama/ollama/releases.atom"],
  "Filters": { "Exclude": ["/-rc\\d+/"], "Fields": ["title"] }
}
```

Every Steam game works the same way through its store RSS, `https://store.steampowered.com/feeds/news/app/<AppID>/`.

For a site that is not on any list its address is enough: XFeeder's Beta finds the feed by itself (`"RSS": ["https://sekurak.pl/"]`). Tested on 2026-12-23 on the front pages of 252 sites from [reading/](reading/tech.md): 237 led to a feed, most of the others refuse every request. `xfeeder preview https://sekurak.pl/` shows which feed it is.

The JSON, HTML and Markdown sources are documented here so the planned XFeeder trackers can use them.

## Keeping it up to date

- Last full check: **2026-11-23**; the sites in `reading/`: **2026-12-23** (23 of them 2027-01-01), two posts of each all the way to Discord's format.
- When a link breaks, add the new status and date to its row instead of deleting it, so the history stays visible.
- When adding a source, write down: the URL, the format, how to tell patches from other posts, the stable id to dedupe on, the status code you got, and a fallback.
