# Index: everything this database covers

[← Index](README.md) · [Polski](index.pl.md)

Every game, tool, driver and store in this database, A–Z. A game can appear twice: once with its Steam AppID and once with a publisher source.

"XFeeder today" was tested on **2026-11-23** with `xfeeder preview` on the best source of each row (Beta branch, commit 3da345e; ❓ rows researched again the same day):

- ✅: the parser returns real entries. Steam games use the store events JSON, which XFeeder reads since Beta 3da345e (the store RSS still works as the way back).
- ✅ adapter `x.rs` (Beta abc1234): an adapter for this source is on the Beta branch since that commit (2026-12-17/18), not yet in a release.
- 🔧: the source works, but XFeeder sees only the whole page as one entry, or nothing. It needs an adapter (JSON, `__NEXT_DATA__`, HTML list or Markdown).
- ❌: no usable official source; see the row in the linked file for the fallback.
- ❓: not researched yet.

298 rows. The sites to read are sorted by topic in [reading/](reading/polish.md) and not repeated here. Which games have their news in Polish: [games/polish.md](games/polish.md).

| Name | File | Source | XFeeder today |
|---|---|---|---|
| 7 Days to Die | [games/steam.md](games/steam.md) | Steam 251570 | ✅ events JSON / RSS |
| Abiotic Factor | [games/steam.md](games/steam.md) | Steam 427410 | ✅ events JSON / RSS |
| Age of Empires II: Definitive Edition | [games/steam.md](games/steam.md) | Steam 813780 | ✅ events JSON / RSS |
| Age of Empires IV | [games/steam.md](games/steam.md) | Steam 1466860 | ✅ events JSON / RSS |
| AION 2 | [games/steam.md](games/steam.md) | Steam 3393110 | ✅ events JSON / RSS |
| AION 2 | [games/publishers.md](games/publishers.md) | publisher | ✅ board API (announcements, patch notes) |
| Albion Online | [games/steam.md](games/steam.md) | Steam 761890 | ✅ events JSON / RSS |
| AMD Chipset | [drivers.md](drivers.md) | driver | ✅ adapter `amd.rs` (Beta 6e15575) |
| AMD Radeon (Adrenalin) | [drivers.md](drivers.md) | driver | ✅ adapter `amd.rs` (Beta 6e15575) |
| American Truck Simulator | [games/steam.md](games/steam.md) | Steam 270880 | ✅ events JSON / RSS |
| Among Us | [games/steam.md](games/steam.md) | Steam 945360 | ✅ events JSON / RSS |
| Aniimo | [games/steam.md](games/steam.md) | Steam 4126040 | ✅ events JSON / RSS |
| Apex Legends | [games/steam.md](games/steam.md) | Steam 1172470 | ✅ events JSON / RSS |
| Apex Legends | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `ea_news.rs` (Beta c852a18) |
| ARC Raiders | [games/steam.md](games/steam.md) | Steam 1808500 | ✅ events JSON / RSS |
| Arena Breakout: Infinite | [games/steam.md](games/steam.md) | Steam 2073620 | ✅ events JSON / RSS |
| ARK: Survival Ascended | [games/steam.md](games/steam.md) | Steam 2399830 | ✅ events JSON / RSS |
| Arma Reforger | [games/steam.md](games/steam.md) | Steam 1874880 | ✅ events JSON / RSS |
| ARMORED CORE VI FIRES OF RUBICON | [games/steam.md](games/steam.md) | Steam 1888160 | ✅ events JSON / RSS |
| Artificial Analysis | [ai.md](ai.md) | AI tool | ✅ `Settings.HtmlLists` (selectors in ai.md; 12 entries on 2026-12-19) |
| Astroneer | [games/steam.md](games/steam.md) | Steam 361420 | ✅ events JSON / RSS |
| Baldur's Gate 3 | [games/steam.md](games/steam.md) | Steam 1086940 | ✅ events JSON / RSS |
| BattleBit Remastered | [games/steam.md](games/steam.md) | Steam 671860 | ✅ events JSON / RSS |
| Battlefield 2042 | [games/steam.md](games/steam.md) | Steam 1517290 | ✅ events JSON / RSS |
| Battlefield 6 | [games/steam.md](games/steam.md) | Steam 2807960 | ✅ events JSON / RSS |
| BeamNG.drive | [games/steam.md](games/steam.md) | Steam 284160 | ✅ events JSON / RSS |
| Bellwright | [games/steam.md](games/steam.md) | Steam 1812450 | ✅ events JSON / RSS |
| Black Desert | [games/publishers.md](games/publishers.md) | publisher | ❌ no official source |
| Black Desert Online | [games/steam.md](games/steam.md) | Steam 582660 | ✅ events JSON / RSS |
| Blender | [game-dev.md](game-dev.md) | game dev | ✅ RSS/Atom |
| Bodycam | [games/steam.md](games/steam.md) | Steam 2406770 | ✅ events JSON / RSS |
| boop.pl | [tracked.md](tracked.md) | news / video | ✅ RSS (home only; the VPS gets 403) |
| Borderlands 4 | [games/steam.md](games/steam.md) | Steam 1285190 | ✅ events JSON / RSS |
| Brawlhalla | [games/steam.md](games/steam.md) | Steam 291550 | ✅ events JSON / RSS |
| Brighter Shores | [games/steam.md](games/steam.md) | Steam 2791440 | ✅ events JSON / RSS |
| Call of Duty / Warzone | [games/publishers.md](games/publishers.md) | publisher | ✅ `Settings.HtmlLists` (selectors in games/publishers.md; 38 entries on 2026-12-19) |
| Call of Duty: Modern Warfare 4 | [games/steam.md](games/steam.md) | Steam 4435490 | ✅ events JSON / RSS |
| ChatGPT | [ai.md](ai.md) | AI tool | ✅ adapter `helpcenter.rs` (Beta 6b7f53f) |
| Cities: Skylines II | [games/steam.md](games/steam.md) | Steam 949230 | ✅ events JSON / RSS |
| Claude (API / platform) | [ai.md](ai.md) | AI tool | ✅ RSS/Atom |
| Claude (apps) | [ai.md](ai.md) | AI tool | ✅ RSS: moved to claude.com/changelog (`rss.xml`) |
| Claude Code | [ai.md](ai.md) | AI tool | ✅ Atom |
| Company of Heroes 3 | [games/steam.md](games/steam.md) | Steam 1677280 | ✅ events JSON / RSS |
| Conan Exiles | [games/steam.md](games/steam.md) | Steam 440900 | ✅ events JSON / RSS |
| Core Keeper | [games/steam.md](games/steam.md) | Steam 1621690 | ✅ events JSON / RSS |
| Counter-Strike 2 | [games/steam.md](games/steam.md) | Steam 730 | ✅ events JSON / RSS |
| Crimson Desert | [games/steam.md](games/steam.md) | Steam 3321460 | ✅ events JSON / RSS |
| Crusader Kings III | [games/steam.md](games/steam.md) | Steam 1158310 | ✅ events JSON / RSS |
| Cursor | [ai.md](ai.md) | AI tool | ✅ RSS/Atom |
| Cyberpunk 2077 | [games/steam.md](games/steam.md) | Steam 1091500 | ✅ events JSON / RSS |
| Dark and Darker | [games/steam.md](games/steam.md) | Steam 2016590 | ✅ events JSON / RSS |
| DayZ | [games/steam.md](games/steam.md) | Steam 221100 | ✅ events JSON / RSS |
| Deadlock | [games/steam.md](games/steam.md) | Steam 1422450 | ✅ events JSON / RSS |
| Deep Rock Galactic | [games/steam.md](games/steam.md) | Steam 548430 | ✅ events JSON / RSS |
| Deep Rock Galactic: Rogue Core | [games/steam.md](games/steam.md) | Steam 2605790 | ✅ events JSON / RSS |
| Deep Rock Galactic: Survivor | [games/steam.md](games/steam.md) | Steam 2321470 | ✅ events JSON / RSS |
| Delta Force | [games/steam.md](games/steam.md) | Steam 2507950 | ✅ events JSON / RSS |
| Destiny 2 | [games/steam.md](games/steam.md) | Steam 1085660 | ✅ events JSON / RSS |
| Destiny 2 | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS/Atom |
| Diablo II: Resurrected | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Diablo III | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Diablo Immortal | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Diablo IV | [games/steam.md](games/steam.md) | Steam 2344520 | ✅ events JSON / RSS |
| Diablo IV | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Don't Starve Together | [games/steam.md](games/steam.md) | Steam 322330 | ✅ events JSON / RSS |
| Dota 2 | [games/steam.md](games/steam.md) | Steam 570 | ✅ events JSON / RSS |
| Dune: Awakening | [games/steam.md](games/steam.md) | Steam 1172710 | ✅ events JSON / RSS |
| EA SPORTS FC | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `ea_news.rs` (Beta c852a18) |
| EA SPORTS FC 27 | [games/steam.md](games/steam.md) | Steam 4080220 | ✅ events JSON / RSS |
| ELDEN RING | [games/steam.md](games/steam.md) | Steam 1245620 | ✅ events JSON / RSS |
| ELDEN RING NIGHTREIGN | [games/steam.md](games/steam.md) | Steam 2622380 | ✅ events JSON / RSS |
| Elder Scrolls Online | [games/steam.md](games/steam.md) | Steam 306130 | ✅ events JSON / RSS |
| Elder Scrolls Online | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS/Atom |
| Enlisted | [games/steam.md](games/steam.md) | Steam 2051620 | ✅ events JSON / RSS |
| Enshrouded | [games/steam.md](games/steam.md) | Steam 1203620 | ✅ events JSON / RSS |
| Epic Games | [free-stuff.md](free-stuff.md) | free games | ✅ parseFreeGames (Beta 95be43f) |
| Escape from Tarkov | [games/publishers.md](games/publishers.md) | publisher | ❌ no official source |
| Euro Truck Simulator 2 | [games/steam.md](games/steam.md) | Steam 227300 | ✅ events JSON / RSS |
| Europa Universalis V | [games/steam.md](games/steam.md) | Steam 3450310 | ✅ events JSON / RSS |
| EVE Online | [games/steam.md](games/steam.md) | Steam 8500 | ✅ events JSON / RSS |
| Factorio | [games/steam.md](games/steam.md) | Steam 427520 | ✅ events JSON / RSS |
| Fall Guys | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `epic_news.rs` (Beta 25d560f) |
| Fallout 76 | [games/steam.md](games/steam.md) | Steam 1151340 | ✅ events JSON / RSS |
| FANTASY LIFE i: The Girl Who Steals Time | [games/steam.md](games/steam.md) | Steam 2993780 | ✅ events JSON / RSS |
| Far West | [games/steam.md](games/steam.md) | Steam 3124540 | ✅ events JSON / RSS |
| Farever | [games/steam.md](games/steam.md) | Steam 3672400 | ✅ events JSON / RSS |
| Farlight 84 | [games/steam.md](games/steam.md) | Steam 1928420 | ✅ events JSON / RSS |
| Farming Simulator 25 | [games/steam.md](games/steam.md) | Steam 2300320 | ✅ events JSON / RSS |
| Final Fantasy XIV | [games/steam.md](games/steam.md) | Steam 39210 | ✅ events JSON / RSS |
| Final Fantasy XIV | [games/publishers.md](games/publishers.md) | publisher | ✅ Atom |
| FMHY tracker | [tracked.md](tracked.md) | news / video | ✅ RSS |
| For Honor | [games/steam.md](games/steam.md) | Steam 304390 | ✅ events JSON / RSS |
| Fortnite | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `epic_news.rs` (Beta 234d147) |
| Forza Horizon 5 | [games/steam.md](games/steam.md) | Steam 1551360 | ✅ events JSON / RSS |
| Forza Horizon 6 | [games/steam.md](games/steam.md) | Steam 2483190 | ✅ events JSON / RSS |
| FragPunk | [games/steam.md](games/steam.md) | Steam 2943650 | ✅ events JSON / RSS |
| Garry's Mod | [games/steam.md](games/steam.md) | Steam 4000 | ✅ events JSON / RSS |
| Gemini (app) | [ai.md](ai.md) | AI tool | ✅ `Settings.HtmlLists` (selectors in ai.md; 20 entries on 2026-12-19, no link per note) |
| Gemini (blog) | [ai.md](ai.md) | AI tool | ✅ RSS/Atom |
| Gemini API | [ai.md](ai.md) | AI tool | ✅ adapter `md_changelog.rs` (Beta 541bb2c) |
| Genshin Impact | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `hoyoverse.rs` (Beta 40bee27) |
| GitHub Copilot | [ai.md](ai.md) | AI tool | ✅ RSS/Atom |
| Godot | [game-dev.md](game-dev.md) | game dev | ✅ Atom |
| GamerPower (itch.io, IndieGala, GOG giveaways, Steam keys, …) | [free-stuff.md](free-stuff.md) | free games | ✅ parseFreeGames (Beta 95be43f) |
| GOG | [free-stuff.md](free-stuff.md) | free games | ✅ parseFreeGames (Beta 95be43f) |
| Grand Theft Auto V | [games/steam.md](games/steam.md) | Steam 271590 | ✅ events JSON / RSS |
| Gray Zone Warfare | [games/steam.md](games/steam.md) | Steam 2479810 | ✅ events JSON / RSS |
| Grok / xAI (API) | [ai.md](ai.md) | AI tool | ✅ adapter `md_changelog.rs` (Beta 541bb2c) |
| Grok / xAI (news) | [ai.md](ai.md) | AI tool | ✅ sitemap `parseSitemap` (Beta 57e4396): `https://x.ai/sitemap.xml` + filter on `link` `/\/news\/./`; the pages' own titles since Beta 78b07c1 |
| Grounded 2 | [games/steam.md](games/steam.md) | Steam 2661300 | ✅ events JSON / RSS |
| gry-wideo.pl | [tracked.md](tracked.md) | news / video | ✅ RSS |
| GTA V / GTA Online | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `rockstar.rs` (Beta f22fde4) |
| Guild Wars 2 | [games/steam.md](games/steam.md) | Steam 1284210 | ✅ events JSON / RSS |
| Guild Wars 2 | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS/Atom (from home only; the VPS gets 403, use Steam) |
| Hades II | [games/steam.md](games/steam.md) | Steam 1145350 | ✅ events JSON / RSS |
| Half-Life | [games/steam.md](games/steam.md) | Steam 70 | ✅ events JSON / RSS |
| Half-Life 2 | [games/steam.md](games/steam.md) | Steam 220 | ✅ events JSON / RSS |
| Half-Life: Alyx | [games/steam.md](games/steam.md) | Steam 546560 | ✅ events JSON / RSS |
| Halls of Torment | [games/steam.md](games/steam.md) | Steam 2218750 | ✅ events JSON / RSS |
| Hearthstone | [games/publishers.md](games/publishers.md) | publisher | ✅ JSON |
| Hearts of Iron IV | [games/steam.md](games/steam.md) | Steam 394360 | ✅ events JSON / RSS |
| Hell Let Loose | [games/steam.md](games/steam.md) | Steam 686810 | ✅ events JSON / RSS |
| Hell Let Loose: Vietnam | [games/steam.md](games/steam.md) | Steam 3079210 | ✅ events JSON / RSS |
| HELLDIVERS 2 | [games/steam.md](games/steam.md) | Steam 553850 | ✅ events JSON / RSS |
| Heroes of Might and Magic: Olden Era | [games/steam.md](games/steam.md) | Steam 3105440 | ✅ events JSON / RSS |
| Heroes of the Storm | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Honkai: Star Rail | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `hoyoverse.rs` (Beta 40bee27) |
| How to Fish | [games/steam.md](games/steam.md) | Steam 4001890 | ✅ events JSON / RSS |
| Hunt: Showdown 1896 | [games/steam.md](games/steam.md) | Steam 594650 | ✅ events JSON / RSS |
| Hytale | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS |
| ICARUS | [games/steam.md](games/steam.md) | Steam 1149460 | ✅ events JSON / RSS |
| Intel Arc | [drivers.md](drivers.md) | driver | ✅ `Settings.HtmlLists` + an honest User-Agent (config in drivers.md; checked 2026-12-19; VPS to recheck) |
| Intel Arc Pro | [drivers.md](drivers.md) | driver | ✅ `Settings.HtmlLists` + an honest User-Agent (config in drivers.md; checked 2026-12-19; VPS to recheck) |
| Intel compute-runtime (Linux) | [drivers.md](drivers.md) | driver | ✅ Atom |
| inZOI | [games/steam.md](games/steam.md) | Steam 2456740 | ✅ events JSON / RSS |
| iRacing | [games/steam.md](games/steam.md) | Steam 266410 | ✅ events JSON / RSS |
| Kingdom Come: Deliverance II | [games/steam.md](games/steam.md) | Steam 1771300 | ✅ events JSON / RSS |
| Last Epoch | [games/steam.md](games/steam.md) | Steam 899770 | ✅ events JSON / RSS |
| League of Legends | [games/publishers.md](games/publishers.md) | publisher | ✅ parseRiot (Beta 95be43f) |
| Left 4 Dead 2 | [games/steam.md](games/steam.md) | Steam 550 | ✅ events JSON / RSS |
| Legends of Runeterra | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `runeterra.rs` (Beta 169c1b2) |
| Lethal Company | [games/steam.md](games/steam.md) | Steam 1966720 | ✅ events JSON / RSS |
| Lost Ark | [games/steam.md](games/steam.md) | Steam 1599340 | ✅ events JSON / RSS |
| Lost Ark | [games/publishers.md](games/publishers.md) | publisher | ✅ `Settings.HtmlLists` (selectors in games/publishers.md; 9 entries on 2026-12-19) |
| lowcygier.pl | [tracked.md](tracked.md) | news / video | ✅ RSS (home only; the VPS gets 403) |
| Mage Arena | [games/steam.md](games/steam.md) | Steam 3716600 | ✅ events JSON / RSS |
| Manor Lords | [games/steam.md](games/steam.md) | Steam 1363080 | ✅ events JSON / RSS |
| MapleStory | [games/steam.md](games/steam.md) | Steam 216150 | ✅ events JSON / RSS |
| Marathon | [games/steam.md](games/steam.md) | Steam 3065800 | ✅ events JSON / RSS |
| Marathon | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS/Atom |
| Marvel Rivals | [games/steam.md](games/steam.md) | Steam 2767030 | ✅ events JSON / RSS |
| Mecha BREAK | [games/steam.md](games/steam.md) | Steam 2452280 | ✅ events JSON / RSS |
| Mechabellum | [games/steam.md](games/steam.md) | Steam 669330 | ✅ events JSON / RSS |
| Megabonk | [games/steam.md](games/steam.md) | Steam 3405340 | ✅ events JSON / RSS |
| Mesa | [drivers.md](drivers.md) | driver | ✅ RSS/Atom |
| Microsoft Flight Simulator | [games/steam.md](games/steam.md) | Steam 2537590 | ✅ events JSON / RSS |
| Minecraft Bedrock | [games/publishers.md](games/publishers.md) | publisher | ✅ JSON |
| Minecraft Java | [games/publishers.md](games/publishers.md) | publisher | ✅ JSON |
| Minion Masters | [games/steam.md](games/steam.md) | Steam 489520 | ✅ events JSON / RSS |
| Mistfall Hunter | [games/steam.md](games/steam.md) | Steam 3282300 | ✅ events JSON / RSS |
| Monster Hunter Wilds | [games/steam.md](games/steam.md) | Steam 2246340 | ✅ events JSON / RSS |
| Mordhau | [games/steam.md](games/steam.md) | Steam 629760 | ✅ events JSON / RSS |
| Mortal Kombat 1 | [games/steam.md](games/steam.md) | Steam 1971870 | ✅ events JSON / RSS |
| Mount & Blade II: Bannerlord | [games/steam.md](games/steam.md) | Steam 261550 | ✅ events JSON / RSS |
| NARAKA: BLADEPOINT | [games/steam.md](games/steam.md) | Steam 1203220 | ✅ events JSON / RSS |
| New World: Aeternum | [games/steam.md](games/steam.md) | Steam 1063730 | ✅ events JSON / RSS |
| No Man's Sky | [games/steam.md](games/steam.md) | Steam 275850 | ✅ events JSON / RSS |
| No More Room in Hell 2 | [games/steam.md](games/steam.md) | Steam 292000 | ✅ events JSON / RSS |
| NVIDIA GeForce Game Ready | [drivers.md](drivers.md) | driver | ✅ adapter `nvidia.rs` (Beta 60dca95) |
| NVIDIA Linux x64 | [drivers.md](drivers.md) | driver | ✅ adapter `nvidia.rs` (Beta 60dca95) |
| NVIDIA Studio | [drivers.md](drivers.md) | driver | ✅ adapter `nvidia.rs` (Beta 60dca95) |
| OBS Studio | [game-dev.md](game-dev.md) | game dev | ✅ Atom |
| Old School RuneScape | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS/Atom |
| Ollama | [ai.md](ai.md) | AI tool | ✅ Atom |
| Once Human | [games/steam.md](games/steam.md) | Steam 2139460 | ✅ events JSON / RSS |
| Onet Wiadomości | [tracked.md](tracked.md) | news / video | ✅ RSS |
| OpenAI API changelog | [ai.md](ai.md) | AI tool | ✅ adapter `md_changelog.rs` (Beta 541bb2c) |
| OpenAI models | [ai.md](ai.md) | AI tool | ✅ adapter `helpcenter.rs` (Beta 6b7f53f) |
| OpenAI news | [ai.md](ai.md) | AI tool | ✅ RSS/Atom |
| OpenClaw | [ai.md](ai.md) | AI tool | ✅ Atom |
| osu! | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `osu.rs` (Beta eea40b6) |
| Overwatch 2 | [games/steam.md](games/steam.md) | Steam 2357570 | ✅ events JSON / RSS |
| Overwatch 2 | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `overwatch.rs` (Beta 93f0af8) |
| Paladins | [games/steam.md](games/steam.md) | Steam 444090 | ✅ events JSON / RSS |
| Palia | [games/steam.md](games/steam.md) | Steam 2707930 | ✅ events JSON / RSS |
| Palworld | [games/steam.md](games/steam.md) | Steam 1623730 | ✅ events JSON / RSS |
| Paralives | [games/steam.md](games/steam.md) | Steam 1118520 | ✅ events JSON / RSS |
| Path of Exile | [games/steam.md](games/steam.md) | Steam 238960 | ✅ events JSON / RSS |
| Path of Exile | [games/publishers.md](games/publishers.md) | publisher | ✅ `Settings.HtmlLists` (selectors in games/publishers.md; 30 entries on 2026-12-19) |
| Path of Exile 2 | [games/steam.md](games/steam.md) | Steam 2694490 | ✅ events JSON / RSS |
| Path of Exile 2 | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `poe2.rs` (Beta 4757674) |
| PAYDAY 3 | [games/steam.md](games/steam.md) | Steam 1272080 | ✅ events JSON / RSS |
| PEAK | [games/steam.md](games/steam.md) | Steam 3527290 | ✅ events JSON / RSS |
| Phantom Blade Zero | [games/steam.md](games/steam.md) | Steam 4115450 | ✅ events JSON / RSS |
| Phasmophobia | [games/steam.md](games/steam.md) | Steam 739630 | ✅ events JSON / RSS |
| Prime Gaming / Luna | [free-stuff.md](free-stuff.md) | free games | ❌ no official source; the news about it: [alerts.md](alerts.md) |
| Project Zomboid | [games/steam.md](games/steam.md) | Steam 108600 | ✅ events JSON / RSS |
| PUBG: BATTLEGROUNDS | [games/steam.md](games/steam.md) | Steam 578080 | ✅ events JSON / RSS |
| R.E.P.O. | [games/steam.md](games/steam.md) | Steam 3241660 | ✅ events JSON / RSS |
| Raft | [games/steam.md](games/steam.md) | Steam 648800 | ✅ events JSON / RSS |
| Rainbow Six Siege | [games/steam.md](games/steam.md) | Steam 359550 | ✅ events JSON / RSS |
| Rainbow Six Siege | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `ubisoft_news.rs` (Beta 9e9a072) |
| Ready or Not | [games/steam.md](games/steam.md) | Steam 1144200 | ✅ events JSON / RSS |
| Red Dead Redemption 2 | [games/steam.md](games/steam.md) | Steam 1174180 | ✅ events JSON / RSS |
| Red Dead Redemption 2 | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `rockstar.rs` (Beta f22fde4) |
| REMATCH | [games/steam.md](games/steam.md) | Steam 2138720 | ✅ events JSON / RSS |
| RimWorld | [games/steam.md](games/steam.md) | Steam 294100 | ✅ events JSON / RSS |
| Risk of Rain 2 | [games/steam.md](games/steam.md) | Steam 632360 | ✅ events JSON / RSS |
| RoadCraft | [games/steam.md](games/steam.md) | Steam 2104890 | ✅ events JSON / RSS |
| Roblox | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS/Atom |
| Roblox | [game-dev.md](game-dev.md) | game dev | ✅ RSS/Atom |
| Rocket League | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `epic_news.rs` (Beta 234d147) |
| RuneScape | [games/steam.md](games/steam.md) | Steam 1343400 | ✅ events JSON / RSS |
| RuneScape | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS/Atom |
| RuneScape: Dragonwilds | [games/steam.md](games/steam.md) | Steam 1374490 | ✅ events JSON / RSS |
| Rust | [games/steam.md](games/steam.md) | Steam 252490 | ✅ events JSON / RSS |
| s&box | [game-dev.md](game-dev.md) | game dev | ✅ RSS/Atom |
| s&box | [games/steam.md](games/steam.md) | Steam 590830 | ✅ events JSON / RSS |
| S.T.A.L.K.E.R. 2: Heart of Chornobyl | [games/steam.md](games/steam.md) | Steam 1643320 | ✅ events JSON / RSS |
| SAND: Raiders of Sophie | [games/steam.md](games/steam.md) | Steam 1431300 | ✅ events JSON / RSS |
| Satisfactory | [games/steam.md](games/steam.md) | Steam 526870 | ✅ events JSON / RSS |
| Schedule I | [games/steam.md](games/steam.md) | Steam 3164500 | ✅ events JSON / RSS |
| Scrap Mechanic | [games/steam.md](games/steam.md) | Steam 387990 | ✅ events JSON / RSS |
| SCUM | [games/steam.md](games/steam.md) | Steam 513710 | ✅ events JSON / RSS |
| Sea of Thieves | [games/steam.md](games/steam.md) | Steam 1172620 | ✅ events JSON / RSS |
| Sid Meier's Civilization VII | [games/steam.md](games/steam.md) | Steam 1295660 | ✅ events JSON / RSS |
| Sins of a Solar Empire II | [games/steam.md](games/steam.md) | Steam 1575940 | ✅ events JSON / RSS |
| skate | [games/steam.md](games/steam.md) | Steam 3354750 | ✅ events JSON / RSS |
| Skull and Bones | [games/steam.md](games/steam.md) | Steam 2853730 | ✅ events JSON / RSS |
| Slay the Spire 2 | [games/steam.md](games/steam.md) | Steam 2868840 | ✅ events JSON / RSS |
| SMITE 2 | [games/steam.md](games/steam.md) | Steam 2437170 | ✅ events JSON / RSS |
| Sons Of The Forest | [games/steam.md](games/steam.md) | Steam 1326470 | ✅ events JSON / RSS |
| Space Engineers | [games/steam.md](games/steam.md) | Steam 244850 | ✅ events JSON / RSS |
| Splitgate 2 | [games/publishers.md](games/publishers.md) | publisher | 🔧 Nuxt `_payload.json` found (needs a decoder); the studio posted its postmortem on 2026-12-15; Steam works |
| Splitgate 2 | [games/steam.md](games/steam.md) | Steam 2918300 | ✅ events JSON / RSS |
| Squad | [games/steam.md](games/steam.md) | Steam 393380 | ✅ events JSON / RSS |
| STALZONE | [games/steam.md](games/steam.md) | Steam 1818450 | ✅ events JSON / RSS |
| Star Citizen | [games/publishers.md](games/publishers.md) | publisher | ✅ status RSS, filter `Live Deployment` (268 entries on 2026-12-19) |
| Star Trek Online | [games/steam.md](games/steam.md) | Steam 9900 | ✅ events JSON / RSS |
| STAR WARS: The Old Republic | [games/steam.md](games/steam.md) | Steam 1286830 | ✅ events JSON / RSS |
| StarCraft II | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Stardew Valley | [games/steam.md](games/steam.md) | Steam 413150 | ✅ events JSON / RSS |
| Starfield | [games/steam.md](games/steam.md) | Steam 1716740 | ✅ events JSON / RSS |
| StarRupture | [games/steam.md](games/steam.md) | Steam 1631270 | ✅ events JSON / RSS |
| Starship Troopers: Extermination | [games/steam.md](games/steam.md) | Steam 1268750 | ✅ events JSON / RSS |
| Steam Deck | [games/steam.md](games/steam.md) | Steam 1675200 | ✅ events JSON / RSS |
| Steam News | [games/steam.md](games/steam.md) | Steam 593110 | ✅ events JSON / RSS |
| Steam: free to keep | [free-stuff.md](free-stuff.md) | free games | ✅ parseFreeGames (Beta 95be43f) |
| Steam: free weekend | [free-stuff.md](free-stuff.md) | free games | ✅ of every game: `steampics://free` (Beta 801a458); of chosen games: `IStoreBrowseService/GetItems` with their appids (Beta c3d1491) |
| Steam: big announcements, new games of a studio, a publisher or a series, new add-ons of a game | [games/steam.md](games/steam.md#what-steam-answers-without-a-key) | Steam | ✅ `#new` pages of the store (Beta 715f335, a768da2) |
| Steam: sales and offers that Valve shows its players | [games/steam.md](games/steam.md#what-steam-answers-without-a-key) | Steam | ✅ messages of the client and deals of the front page (Beta 40c448d, e206973) |
| Steam: discounts and releases of the games on a wishlist | [games/steam.md](games/steam.md#what-steam-answers-without-a-key) | Steam | ✅ the page of the wishlist, also with the address of its "Share" button (Beta 8650395) |
| Steam: week's best sellers and most played games | [games/steam.md](games/steam.md#what-steam-answers-without-a-key) | Steam | ✅ `store.steampowered.com/charts/…` (Beta 40c448d, 12d8218) |
| Steam: what changed in each build of CS2, Dota 2, Deadlock | [games/steam.md](games/steam.md#gametracking-file-level-changes-of-valve-games) | SteamDB on GitHub | ✅ comments on commits (Beta 889d20c) |
| Stellaris | [games/steam.md](games/steam.md) | Steam 281990 | ✅ events JSON / RSS |
| Subnautica 2 | [games/steam.md](games/steam.md) | Steam 1962700 | ✅ events JSON / RSS |
| Subnautica: Below Zero | [games/steam.md](games/steam.md) | Steam 848450 | ✅ events JSON / RSS |
| Sunkenland | [games/steam.md](games/steam.md) | Steam 2080690 | ✅ events JSON / RSS |
| Supermarket Simulator | [games/steam.md](games/steam.md) | Steam 2670630 | ✅ events JSON / RSS |
| SUPERVIVE | [games/steam.md](games/steam.md) | Steam 1283700 | ✅ events JSON / RSS |
| Team Fortress 2 | [games/steam.md](games/steam.md) | Steam 440 | ✅ events JSON / RSS |
| Teamfight Tactics | [games/publishers.md](games/publishers.md) | publisher | ✅ parseRiot (Beta 95be43f) |
| Tekken 8 | [games/steam.md](games/steam.md) | Steam 1778820 | ✅ events JSON / RSS |
| Terraria | [games/steam.md](games/steam.md) | Steam 105600 | ✅ events JSON / RSS |
| The Blood of Dawnwalker | [games/steam.md](games/steam.md) | Steam 3751260 | ✅ events JSON / RSS |
| The Division 2 | [games/steam.md](games/steam.md) | Steam 2221490 | ✅ events JSON / RSS |
| THE FINALS | [games/steam.md](games/steam.md) | Steam 2073850 | ✅ events JSON / RSS |
| The First Descendant | [games/steam.md](games/steam.md) | Steam 2074920 | ✅ events JSON / RSS |
| The Isle | [games/steam.md](games/steam.md) | Steam 376210 | ✅ events JSON / RSS |
| The Outlast Trials | [games/steam.md](games/steam.md) | Steam 1304930 | ✅ events JSON / RSS |
| The Riftbreaker | [games/steam.md](games/steam.md) | Steam 780310 | ✅ events JSON / RSS |
| The Sims 4 | [games/steam.md](games/steam.md) | Steam 1222670 | ✅ events JSON / RSS |
| THRONE AND LIBERTY | [games/steam.md](games/steam.md) | Steam 2429640 | ✅ events JSON / RSS |
| Total War: WARHAMMER III | [games/steam.md](games/steam.md) | Steam 1142710 | ✅ events JSON / RSS |
| Ubisoft / EA freebies | [free-stuff.md](free-stuff.md) | free games | ❌ no official source |
| Unity | [game-dev.md](game-dev.md) | game dev | ✅ adapter `unity.rs` (Beta 20128d9) |
| Unreal Engine | [game-dev.md](game-dev.md) | game dev | ✅ RSS |
| Unturned | [games/steam.md](games/steam.md) | Steam 304930 | ✅ events JSON / RSS |
| V Rising | [games/steam.md](games/steam.md) | Steam 1604030 | ✅ events JSON / RSS |
| Valheim | [games/steam.md](games/steam.md) | Steam 892970 | ✅ events JSON / RSS |
| Valorant | [games/publishers.md](games/publishers.md) | publisher | ✅ parseRiot (Beta 95be43f) |
| Vermintide 2 | [games/steam.md](games/steam.md) | Steam 552500 | ✅ events JSON / RSS |
| Victoria 3 | [games/steam.md](games/steam.md) | Steam 529340 | ✅ events JSON / RSS |
| VRChat | [games/steam.md](games/steam.md) | Steam 438100 | ✅ events JSON / RSS |
| War Thunder | [games/steam.md](games/steam.md) | Steam 236390 | ✅ events JSON / RSS |
| War Thunder | [games/publishers.md](games/publishers.md) | publisher | ✅ `Settings.HtmlLists` (selectors in games/publishers.md; 12 entries on 2026-12-19) |
| WARDOGS | [games/steam.md](games/steam.md) | Steam 1867240 | ✅ events JSON / RSS |
| Warframe | [games/steam.md](games/steam.md) | Steam 230410 | ✅ events JSON / RSS |
| Warhammer 40,000: Darktide | [games/steam.md](games/steam.md) | Steam 1361210 | ✅ events JSON / RSS |
| Warhammer 40,000: Space Marine 2 | [games/steam.md](games/steam.md) | Steam 2183900 | ✅ events JSON / RSS |
| Where Winds Meet | [games/steam.md](games/steam.md) | Steam 3564740 | ✅ events JSON / RSS |
| Windrose | [games/steam.md](games/steam.md) | Steam 3041230 | ✅ events JSON / RSS |
| World of Tanks | [games/steam.md](games/steam.md) | Steam 1407200 | ✅ events JSON / RSS |
| World of Tanks | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS/Atom |
| World of Warcraft (+ Classic) | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| World of Warships | [games/steam.md](games/steam.md) | Steam 552990 | ✅ events JSON / RSS |
| World of Warships | [games/publishers.md](games/publishers.md) | publisher | ✅ RSS/Atom |
| Wuthering Waves | [games/steam.md](games/steam.md) | Steam 3513350 | ✅ events JSON / RSS |
| Wuthering Waves | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `kuro.rs` (Beta 8a76739) |
| Xbox PC Game Pass | [free-stuff.md](free-stuff.md) | free games | ✅ adapter `gamepass.rs` (Beta 605482f): lists Recently added, Coming to Game Pass, Leaving soon, EA Play Games (checked 18.12) |
| YouTube channels (4) | [tracked.md](tracked.md) | news / video | ✅ Atom |
| Yu-Gi-Oh! Master Duel | [games/steam.md](games/steam.md) | Steam 1449850 | ✅ events JSON / RSS |
| Zenless Zone Zero | [games/steam.md](games/steam.md) | Steam 4162040 | ✅ events JSON / RSS |
| Zenless Zone Zero | [games/publishers.md](games/publishers.md) | publisher | ✅ adapter `hoyoverse.rs` (Beta 5851e74) |
