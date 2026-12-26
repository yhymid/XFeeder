# Game news in Polish

[← Index](../README.md) · [Polski](polish.pl.md)

Which studios write their news in Polish themselves, and the address that gives it. Checked **2026-12-25** with XFeeder (Beta): every list read in English and in Polish and compared field by field. "In Polish" is how many posts of the list have a title of their own there; the rest is in English in the Polish list, too.

## Steam: one line for all games

Steam gives the news of a game in the language that is asked for, where the studio has translated them. XFeeder asks for it:

- **all games and groups at once** (Beta ae478a5): `"Settings": { "SteamLanguage": "polish" }`. The addresses stay as they are.
- **one game**: `?l=polish` at the end of its RSS address, `https://store.steampowered.com/feeds/news/app/730/?l=polish`, or `lang_list=12` in the address of the store's events (12 is Polish, 0 is English).

Of the 203 games in [steam.md](steam.md), 49 had some of their ten newest posts in Polish, 25 at least half, 17 nine or ten. The others come in English, as before. In all 203 the entries, their links and their dates are the same in both languages, so nothing is posted twice when the language is changed.

| Game | AppID | Of the ten newest |
|---|---|---|
| Albion Online | 761890 | 10 |
| Counter-Strike 2 | 730 | 10 |
| Crimson Desert | 3321460 | 10 |
| Deadlock | 1422450 | 10 |
| Destiny 2 | 1085660 | 10 |
| Dota 2 | 570 | 10 |
| Grand Theft Auto V | 271590 | 10 |
| Marathon | 3065800 | 10 |
| Mortal Kombat 1 | 1971870 | 10 |
| Red Dead Redemption 2 | 1174180 | 10 |
| Team Fortress 2 | 440 | 10 |
| Cyberpunk 2077 | 1091500 | 9 |
| Farever | 3672400 | 9 |
| Starfield | 1716740 | 9 |
| Steam News | 593110 | 9 |
| Warframe | 230410 | 9 |
| World of Tanks | 1407200 | 9 |
| Battlefield 2042 | 1517290 | 8 |
| Heroes of Might and Magic: Olden Era | 3105440 | 8 |
| Steam Deck | 1675200 | 8 |
| EA SPORTS FC 27 | 4080220 | 7 |
| Rainbow Six Siege | 359550 | 7 |
| Last Epoch | 899770 | 6 |
| Slay the Spire 2 | 2868840 | 6 |
| World of Warships | 552990 | 5 |

Fewer than half: For Honor (4), Half-Life: Alyx (4), inZOI (4), The First Descendant (4), Battlefield 6 (3), How to Fish (3), Sins of a Solar Empire II (3), Arma Reforger (2), Borderlands 4 (2), DayZ (2), Half-Life 2 (2), Risk of Rain 2 (2), Sid Meier's Civilization VII (2), Subnautica 2 (2), Conan Exiles (1), ELDEN RING NIGHTREIGN (1), Europa Universalis V (1), Half-Life (1), HELLDIVERS 2 (1), Skull and Bones (1), Stellaris (1), SUPERVIVE (1), The Division 2 (1), Windrose (1).

Steam's own groups with news in Polish: 27766192 (the Steam client), 4145017, 39049601, 32989758; not 4397053 (the client's beta). Address: `https://store.steampowered.com/feeds/news/group/<number>?l=polish`.

**ETag and language**: Steam answers `304 Not Modified` to the `ETag` of a feed's English answer also when the Polish one is asked for. A client that changes the language has to ask without it once.

## Publishers' own lists

| Game | Address | In Polish | Newest | Note |
|---|---|---|---|---|
| Cyberpunk 2077 | `https://www.cyberpunk.net/pl/news/` | 17/17 | 2026-12-20 | a page read by its links, looked at on 2026-12-26 (Beta 960c03f, [pages.md](../pages.md)) |
| The Witcher 3 and 4 | `https://www.thewitcher.com/pl/news#links` | 12/12 | 2026-12-20 | the same |
| Wild Rift | `https://wildrift.leagueoflegends.com/pl-pl/news/#links` | 7/7 | 2026-12-23 | the same |
| League of Legends: patch notes | `https://www.leagueoflegends.com/pl-pl/news/tags/patch-notes/` | 29/30 | 2026-12-08 | — |
| League of Legends: all news | `https://www.leagueoflegends.com/pl-pl/news/` | 30/30 | 2026-12-18 | — |
| Teamfight Tactics | `https://teamfighttactics.leagueoflegends.com/pl-pl/news/tags/patch-notes/` | 30/30 | 2026-12-15 | — |
| Valorant | `https://playvalorant.com/pl-pl/news/tags/patch-notes/` | 30/30 | 2026-12-01 | — |
| Legends of Runeterra | `https://playruneterra.com/api/articles?locale=pl-pl&offset=0&limit=10` | 10/10 | 2026-12-01 | — |
| Diablo IV | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt795c314400d7ded9` | 24/24 | 2026-12-17 | — |
| Diablo III | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt2031aef34200656d` | 18/18 | 2026-12-23 | — |
| Diablo II: Resurrected | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt54fbd3787a705054` | 19/19 | 2026-12-10 | — |
| Diablo Immortal | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt525c436e4a1b0a97` | 24/24 | 2026-12-01 | — |
| Heroes of the Storm | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt2e50e1521bb84dc6` | 21/21 | 2026-11-23 | — |
| StarCraft II | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=bltede2389c0a8885aa` | 21/21 | 2026-10-07 | — |
| World of Warcraft | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt2caca37e42f19839` | 18/18 | 2026-06-02 | nothing since June: take the English list for patch notes |
| Overwatch 2 | `https://overwatch.blizzard.com/pl-pl/news/patch-notes/` | 7/7 | 2026-12-23 | — |
| Hearthstone | `https://hearthstone.blizzard.com/pl-pl/api/blog/articleList/?page=1&pageSize=12` | 12/12 | 2026-12-18 | — |
| Apex Legends | `https://www.ea.com/pl/games/apex-legends/apex-legends/news?type=game-updates` | 14/14 | 2026-12-03 | — |
| Battlefield 6 | `https://www.ea.com/pl/games/battlefield/battlefield-6/news` | 13/14 | 2026-12-22 | — |
| The Sims 4 | `https://www.ea.com/pl/games/the-sims/the-sims-4/news` | 12/14 | 2026-12-16 | — |
| EA SPORTS FC 27 | `https://www.ea.com/pl/games/ea-sports-fc/fc-27/news` | 10/14 | 2026-12-18 | — |
| The Division 2 | `https://www.ubisoft.com/pl-pl/game/the-division/the-division-2/news-updates` | 3/6 | 2026-12-17 | — |
| For Honor | `https://www.ubisoft.com/pl-pl/game/for-honor/news-updates` | 3/5 | 2026-12-10 | patch notes in English |
| Rainbow Six Siege | `https://www.ubisoft.com/pl-pl/game/rainbow-six/siege/news-updates` | 3/7 | 2026-12-22 | — |
| GTA Online | `https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22pl_pl%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D` | 10/10 | 2026-12-10 | Red Dead Online: `tagId%3A736`; other games: [publishers.md](publishers.md). Links lead to the Polish pages (Beta f9f8d4a) |
| Fortnite | `https://www.fortnite.com/news.data?lang=pl` | 13/13 | 2026-12-17 | with dates since Beta 80f50a3 |
| Fall Guys | `https://www.fallguys.com/news?lang=pl` | 18/20 | 2026-03-10 | — |
| Destiny 2, Marathon | `https://www.bungie.net/pl/rss/News` | 24/25 | 2026-12-16 | RSS |
| World of Tanks | `https://worldoftanks.eu/pl/rss/news/` | 20/20 | 2026-12-24 | RSS; updates only: `https://worldoftanks.eu/pl/rss/news/updates/` |
| World of Warships | `https://worldofwarships.eu/pl/rss/news/` | 49/50 | 2026-12-24 | RSS |
| War Thunder | `https://warthunder.com/pl/game/changelog/` | 12/12 | 2026-12-24 | needs the `HtmlLists` entry of [publishers.md](publishers.md) with `/pl/` in place of `/en/` |

A list under another address is a new source for XFeeder: what is in it at the first check counts as seen, nothing is posted again.

`FullText: true` takes the whole Polish article for Riot, Blizzard, EA, Ubisoft and Fall Guys, as it does for the English ones.

## Shops and subscriptions

- **Game Pass** ([free-stuff.md](../free-stuff.md)): `language=pl-pl` in the address of a list. Names stay as they are, what a game is about is in Polish (Beta e8ad9cc).
- **Steam's store** (new games, discounts, charts, wishlists): in Polish with `SteamLanguage` or `l=polish`, or by itself when `Settings.Language` is `"pl"` (Beta 24482fc).

## Not in Polish, or not readable

| Source | What was found on 2026-12-25 |
|---|---|
| HoYoverse (Genshin Impact, Honkai: Star Rail, Zenless Zone Zero) | `sLangKey=pl-pl` gives an empty list |
| Xbox Wire | `news.xbox.com/pl-pl/feed/`: 404 |
| Minecraft | the community feed under `pl-pl` is in Spanish; the page of articles gives a program no list, in English neither |
| GOG | `gog.com/pl/news`: the same English posts |
| NVIDIA GeForce, Diablo Immortal (their own sites) | the pages give a program no list, in either language. Diablo Immortal is in Blizzard's list above |
| Rocket League, Epic Games Store news | answer 403 from here: not checked |

Outside of games: `https://blog.google/intl/pl-pl/rss/` and `https://news.samsung.com/pl/feed` are current and in Polish; `https://news.microsoft.com/pl-pl/feed/` has nothing since May 2025.
