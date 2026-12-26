# Spis: wszystko, co obejmuje ta baza

[← Spis](README.pl.md) · [English](index.md)

Każda gra, narzędzie, sterownik i sklep z tej bazy, od A do Z. Gra może pojawić się dwa razy: raz ze swoim AppID na Steamie i raz ze źródłem wydawcy.

„XFeeder dziś” przetestowano **2026-11-23** przez `xfeeder preview` na najlepszym źródle każdego wiersza (gałąź Beta, commit 3da345e; wiersze ❓ zbadano ponownie tego samego dnia):

- ✅: parser zwraca prawdziwe wpisy. Gry ze Steama używają JSON-a wydarzeń sklepu, który XFeeder czyta od Bety 3da345e (RSS sklepu nadal działa jako droga powrotu).
- ✅ adapter `x.rs` (Beta abc1234): adapter tego źródła jest na gałęzi Beta od tego commita (2026-12-17/18), jeszcze nie w wydaniu.
- 🔧: źródło działa, ale XFeeder widzi tylko całą stronę jako jeden wpis albo nic. Potrzebny adapter (JSON, `__NEXT_DATA__`, lista HTML albo Markdown).
- ❌: brak użytecznego oficjalnego źródła; zapasowe jest w wierszu w podlinkowanym pliku.
- ❓: jeszcze niezbadane.

298 wierszy. Strony do czytania są ułożone tematami w [reading/](reading/polish.pl.md) i tu się nie powtarzają. Które gry mają newsy po polsku: [games/polish.pl.md](games/polish.pl.md).

| Nazwa | Plik | Źródło | XFeeder dziś |
|---|---|---|---|
| 7 Days to Die | [games/steam.pl.md](games/steam.pl.md) | Steam 251570 | ✅ JSON wydarzeń / RSS |
| Abiotic Factor | [games/steam.pl.md](games/steam.pl.md) | Steam 427410 | ✅ JSON wydarzeń / RSS |
| Age of Empires II: Definitive Edition | [games/steam.pl.md](games/steam.pl.md) | Steam 813780 | ✅ JSON wydarzeń / RSS |
| Age of Empires IV | [games/steam.pl.md](games/steam.pl.md) | Steam 1466860 | ✅ JSON wydarzeń / RSS |
| AION 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 3393110 | ✅ JSON wydarzeń / RSS |
| AION 2 | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ API tablic (ogłoszenia, notki aktualizacji) |
| Albion Online | [games/steam.pl.md](games/steam.pl.md) | Steam 761890 | ✅ JSON wydarzeń / RSS |
| AMD Chipset | [drivers.pl.md](drivers.pl.md) | driver | ✅ adapter `amd.rs` (Beta 6e15575) |
| AMD Radeon (Adrenalin) | [drivers.pl.md](drivers.pl.md) | driver | ✅ adapter `amd.rs` (Beta 6e15575) |
| American Truck Simulator | [games/steam.pl.md](games/steam.pl.md) | Steam 270880 | ✅ JSON wydarzeń / RSS |
| Among Us | [games/steam.pl.md](games/steam.pl.md) | Steam 945360 | ✅ JSON wydarzeń / RSS |
| Aniimo | [games/steam.pl.md](games/steam.pl.md) | Steam 4126040 | ✅ JSON wydarzeń / RSS |
| Apex Legends | [games/steam.pl.md](games/steam.pl.md) | Steam 1172470 | ✅ JSON wydarzeń / RSS |
| Apex Legends | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `ea_news.rs` (Beta c852a18) |
| ARC Raiders | [games/steam.pl.md](games/steam.pl.md) | Steam 1808500 | ✅ JSON wydarzeń / RSS |
| Arena Breakout: Infinite | [games/steam.pl.md](games/steam.pl.md) | Steam 2073620 | ✅ JSON wydarzeń / RSS |
| ARK: Survival Ascended | [games/steam.pl.md](games/steam.pl.md) | Steam 2399830 | ✅ JSON wydarzeń / RSS |
| Arma Reforger | [games/steam.pl.md](games/steam.pl.md) | Steam 1874880 | ✅ JSON wydarzeń / RSS |
| ARMORED CORE VI FIRES OF RUBICON | [games/steam.pl.md](games/steam.pl.md) | Steam 1888160 | ✅ JSON wydarzeń / RSS |
| Artificial Analysis | [ai.pl.md](ai.pl.md) | AI tool | ✅ `Settings.HtmlLists` (selektory w ai.pl.md; 12 wpisów 2026-12-19) |
| Astroneer | [games/steam.pl.md](games/steam.pl.md) | Steam 361420 | ✅ JSON wydarzeń / RSS |
| Baldur's Gate 3 | [games/steam.pl.md](games/steam.pl.md) | Steam 1086940 | ✅ JSON wydarzeń / RSS |
| BattleBit Remastered | [games/steam.pl.md](games/steam.pl.md) | Steam 671860 | ✅ JSON wydarzeń / RSS |
| Battlefield 2042 | [games/steam.pl.md](games/steam.pl.md) | Steam 1517290 | ✅ JSON wydarzeń / RSS |
| Battlefield 6 | [games/steam.pl.md](games/steam.pl.md) | Steam 2807960 | ✅ JSON wydarzeń / RSS |
| BeamNG.drive | [games/steam.pl.md](games/steam.pl.md) | Steam 284160 | ✅ JSON wydarzeń / RSS |
| Bellwright | [games/steam.pl.md](games/steam.pl.md) | Steam 1812450 | ✅ JSON wydarzeń / RSS |
| Black Desert | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ❌ brak oficjalnego źródła |
| Black Desert Online | [games/steam.pl.md](games/steam.pl.md) | Steam 582660 | ✅ JSON wydarzeń / RSS |
| Blender | [game-dev.pl.md](game-dev.pl.md) | game dev | ✅ RSS/Atom |
| Bodycam | [games/steam.pl.md](games/steam.pl.md) | Steam 2406770 | ✅ JSON wydarzeń / RSS |
| boop.pl | [tracked.pl.md](tracked.pl.md) | news / video | ✅ RSS (tylko z domu; VPS dostaje 403) |
| Borderlands 4 | [games/steam.pl.md](games/steam.pl.md) | Steam 1285190 | ✅ JSON wydarzeń / RSS |
| Brawlhalla | [games/steam.pl.md](games/steam.pl.md) | Steam 291550 | ✅ JSON wydarzeń / RSS |
| Brighter Shores | [games/steam.pl.md](games/steam.pl.md) | Steam 2791440 | ✅ JSON wydarzeń / RSS |
| Call of Duty / Warzone | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ `Settings.HtmlLists` (selektory w games/publishers.pl.md; 38 wpisów 2026-12-19) |
| Call of Duty: Modern Warfare 4 | [games/steam.pl.md](games/steam.pl.md) | Steam 4435490 | ✅ JSON wydarzeń / RSS |
| ChatGPT | [ai.pl.md](ai.pl.md) | AI tool | ✅ adapter `helpcenter.rs` (Beta 6b7f53f) |
| Cities: Skylines II | [games/steam.pl.md](games/steam.pl.md) | Steam 949230 | ✅ JSON wydarzeń / RSS |
| Claude (API / platform) | [ai.pl.md](ai.pl.md) | AI tool | ✅ RSS/Atom |
| Claude (apps) | [ai.pl.md](ai.pl.md) | AI tool | ✅ RSS: przeniesione na claude.com/changelog (`rss.xml`) |
| Claude Code | [ai.pl.md](ai.pl.md) | AI tool | ✅ Atom |
| Company of Heroes 3 | [games/steam.pl.md](games/steam.pl.md) | Steam 1677280 | ✅ JSON wydarzeń / RSS |
| Conan Exiles | [games/steam.pl.md](games/steam.pl.md) | Steam 440900 | ✅ JSON wydarzeń / RSS |
| Core Keeper | [games/steam.pl.md](games/steam.pl.md) | Steam 1621690 | ✅ JSON wydarzeń / RSS |
| Counter-Strike 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 730 | ✅ JSON wydarzeń / RSS |
| Crimson Desert | [games/steam.pl.md](games/steam.pl.md) | Steam 3321460 | ✅ JSON wydarzeń / RSS |
| Crusader Kings III | [games/steam.pl.md](games/steam.pl.md) | Steam 1158310 | ✅ JSON wydarzeń / RSS |
| Cursor | [ai.pl.md](ai.pl.md) | AI tool | ✅ RSS/Atom |
| Cyberpunk 2077 | [games/steam.pl.md](games/steam.pl.md) | Steam 1091500 | ✅ JSON wydarzeń / RSS |
| Dark and Darker | [games/steam.pl.md](games/steam.pl.md) | Steam 2016590 | ✅ JSON wydarzeń / RSS |
| DayZ | [games/steam.pl.md](games/steam.pl.md) | Steam 221100 | ✅ JSON wydarzeń / RSS |
| Deadlock | [games/steam.pl.md](games/steam.pl.md) | Steam 1422450 | ✅ JSON wydarzeń / RSS |
| Deep Rock Galactic | [games/steam.pl.md](games/steam.pl.md) | Steam 548430 | ✅ JSON wydarzeń / RSS |
| Deep Rock Galactic: Rogue Core | [games/steam.pl.md](games/steam.pl.md) | Steam 2605790 | ✅ JSON wydarzeń / RSS |
| Deep Rock Galactic: Survivor | [games/steam.pl.md](games/steam.pl.md) | Steam 2321470 | ✅ JSON wydarzeń / RSS |
| Delta Force | [games/steam.pl.md](games/steam.pl.md) | Steam 2507950 | ✅ JSON wydarzeń / RSS |
| Destiny 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 1085660 | ✅ JSON wydarzeń / RSS |
| Destiny 2 | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS/Atom |
| Diablo II: Resurrected | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Diablo III | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Diablo Immortal | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Diablo IV | [games/steam.pl.md](games/steam.pl.md) | Steam 2344520 | ✅ JSON wydarzeń / RSS |
| Diablo IV | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Don't Starve Together | [games/steam.pl.md](games/steam.pl.md) | Steam 322330 | ✅ JSON wydarzeń / RSS |
| Dota 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 570 | ✅ JSON wydarzeń / RSS |
| Dune: Awakening | [games/steam.pl.md](games/steam.pl.md) | Steam 1172710 | ✅ JSON wydarzeń / RSS |
| EA SPORTS FC | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `ea_news.rs` (Beta c852a18) |
| EA SPORTS FC 27 | [games/steam.pl.md](games/steam.pl.md) | Steam 4080220 | ✅ JSON wydarzeń / RSS |
| ELDEN RING | [games/steam.pl.md](games/steam.pl.md) | Steam 1245620 | ✅ JSON wydarzeń / RSS |
| ELDEN RING NIGHTREIGN | [games/steam.pl.md](games/steam.pl.md) | Steam 2622380 | ✅ JSON wydarzeń / RSS |
| Elder Scrolls Online | [games/steam.pl.md](games/steam.pl.md) | Steam 306130 | ✅ JSON wydarzeń / RSS |
| Elder Scrolls Online | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS/Atom |
| Enlisted | [games/steam.pl.md](games/steam.pl.md) | Steam 2051620 | ✅ JSON wydarzeń / RSS |
| Enshrouded | [games/steam.pl.md](games/steam.pl.md) | Steam 1203620 | ✅ JSON wydarzeń / RSS |
| Epic Games | [free-stuff.pl.md](free-stuff.pl.md) | free games | ✅ parseFreeGames (Beta 95be43f) |
| Escape from Tarkov | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ❌ brak oficjalnego źródła |
| Euro Truck Simulator 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 227300 | ✅ JSON wydarzeń / RSS |
| Europa Universalis V | [games/steam.pl.md](games/steam.pl.md) | Steam 3450310 | ✅ JSON wydarzeń / RSS |
| EVE Online | [games/steam.pl.md](games/steam.pl.md) | Steam 8500 | ✅ JSON wydarzeń / RSS |
| Factorio | [games/steam.pl.md](games/steam.pl.md) | Steam 427520 | ✅ JSON wydarzeń / RSS |
| Fall Guys | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `epic_news.rs` (Beta 25d560f) |
| Fallout 76 | [games/steam.pl.md](games/steam.pl.md) | Steam 1151340 | ✅ JSON wydarzeń / RSS |
| FANTASY LIFE i: The Girl Who Steals Time | [games/steam.pl.md](games/steam.pl.md) | Steam 2993780 | ✅ JSON wydarzeń / RSS |
| Far West | [games/steam.pl.md](games/steam.pl.md) | Steam 3124540 | ✅ JSON wydarzeń / RSS |
| Farever | [games/steam.pl.md](games/steam.pl.md) | Steam 3672400 | ✅ JSON wydarzeń / RSS |
| Farlight 84 | [games/steam.pl.md](games/steam.pl.md) | Steam 1928420 | ✅ JSON wydarzeń / RSS |
| Farming Simulator 25 | [games/steam.pl.md](games/steam.pl.md) | Steam 2300320 | ✅ JSON wydarzeń / RSS |
| Final Fantasy XIV | [games/steam.pl.md](games/steam.pl.md) | Steam 39210 | ✅ JSON wydarzeń / RSS |
| Final Fantasy XIV | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ Atom |
| FMHY tracker | [tracked.pl.md](tracked.pl.md) | news / video | ✅ RSS |
| For Honor | [games/steam.pl.md](games/steam.pl.md) | Steam 304390 | ✅ JSON wydarzeń / RSS |
| Fortnite | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `epic_news.rs` (Beta 234d147) |
| Forza Horizon 5 | [games/steam.pl.md](games/steam.pl.md) | Steam 1551360 | ✅ JSON wydarzeń / RSS |
| Forza Horizon 6 | [games/steam.pl.md](games/steam.pl.md) | Steam 2483190 | ✅ JSON wydarzeń / RSS |
| FragPunk | [games/steam.pl.md](games/steam.pl.md) | Steam 2943650 | ✅ JSON wydarzeń / RSS |
| Garry's Mod | [games/steam.pl.md](games/steam.pl.md) | Steam 4000 | ✅ JSON wydarzeń / RSS |
| Gemini (app) | [ai.pl.md](ai.pl.md) | AI tool | ✅ `Settings.HtmlLists` (selektory w ai.pl.md; 20 wpisów 2026-12-19, bez linku do notki) |
| Gemini (blog) | [ai.pl.md](ai.pl.md) | AI tool | ✅ RSS/Atom |
| Gemini API | [ai.pl.md](ai.pl.md) | AI tool | ✅ adapter `md_changelog.rs` (Beta 541bb2c) |
| Genshin Impact | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `hoyoverse.rs` (Beta 40bee27) |
| GitHub Copilot | [ai.pl.md](ai.pl.md) | AI tool | ✅ RSS/Atom |
| Godot | [game-dev.pl.md](game-dev.pl.md) | game dev | ✅ Atom |
| GamerPower (itch.io, IndieGala, GOG giveaways, Steam keys, …) | [free-stuff.pl.md](free-stuff.pl.md) | free games | ✅ parseFreeGames (Beta 95be43f) |
| GOG | [free-stuff.pl.md](free-stuff.pl.md) | free games | ✅ parseFreeGames (Beta 95be43f) |
| Grand Theft Auto V | [games/steam.pl.md](games/steam.pl.md) | Steam 271590 | ✅ JSON wydarzeń / RSS |
| Gray Zone Warfare | [games/steam.pl.md](games/steam.pl.md) | Steam 2479810 | ✅ JSON wydarzeń / RSS |
| Grok / xAI (API) | [ai.pl.md](ai.pl.md) | AI tool | ✅ adapter `md_changelog.rs` (Beta 541bb2c) |
| Grok / xAI (news) | [ai.pl.md](ai.pl.md) | AI tool | ✅ mapa strony `parseSitemap` (Beta 57e4396): `https://x.ai/sitemap.xml` + filtr na `link` `/\/news\/./`; własne tytuły stron od Bety 78b07c1 |
| Grounded 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 2661300 | ✅ JSON wydarzeń / RSS |
| gry-wideo.pl | [tracked.pl.md](tracked.pl.md) | news / video | ✅ RSS |
| GTA V / GTA Online | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `rockstar.rs` (Beta f22fde4) |
| Guild Wars 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 1284210 | ✅ JSON wydarzeń / RSS |
| Guild Wars 2 | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS/Atom (tylko z domu; VPS dostaje 403, użyj Steama) |
| Hades II | [games/steam.pl.md](games/steam.pl.md) | Steam 1145350 | ✅ JSON wydarzeń / RSS |
| Half-Life | [games/steam.pl.md](games/steam.pl.md) | Steam 70 | ✅ JSON wydarzeń / RSS |
| Half-Life 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 220 | ✅ JSON wydarzeń / RSS |
| Half-Life: Alyx | [games/steam.pl.md](games/steam.pl.md) | Steam 546560 | ✅ JSON wydarzeń / RSS |
| Halls of Torment | [games/steam.pl.md](games/steam.pl.md) | Steam 2218750 | ✅ JSON wydarzeń / RSS |
| Hearthstone | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ JSON |
| Hearts of Iron IV | [games/steam.pl.md](games/steam.pl.md) | Steam 394360 | ✅ JSON wydarzeń / RSS |
| Hell Let Loose | [games/steam.pl.md](games/steam.pl.md) | Steam 686810 | ✅ JSON wydarzeń / RSS |
| Hell Let Loose: Vietnam | [games/steam.pl.md](games/steam.pl.md) | Steam 3079210 | ✅ JSON wydarzeń / RSS |
| HELLDIVERS 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 553850 | ✅ JSON wydarzeń / RSS |
| Heroes of Might and Magic: Olden Era | [games/steam.pl.md](games/steam.pl.md) | Steam 3105440 | ✅ JSON wydarzeń / RSS |
| Heroes of the Storm | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Honkai: Star Rail | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `hoyoverse.rs` (Beta 40bee27) |
| How to Fish | [games/steam.pl.md](games/steam.pl.md) | Steam 4001890 | ✅ JSON wydarzeń / RSS |
| Hunt: Showdown 1896 | [games/steam.pl.md](games/steam.pl.md) | Steam 594650 | ✅ JSON wydarzeń / RSS |
| Hytale | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS |
| ICARUS | [games/steam.pl.md](games/steam.pl.md) | Steam 1149460 | ✅ JSON wydarzeń / RSS |
| Intel Arc | [drivers.pl.md](drivers.pl.md) | driver | ✅ `Settings.HtmlLists` + uczciwy User-Agent (config w drivers.pl.md; sprawdzone 2026-12-19; VPS do sprawdzenia) |
| Intel Arc Pro | [drivers.pl.md](drivers.pl.md) | driver | ✅ `Settings.HtmlLists` + uczciwy User-Agent (config w drivers.pl.md; sprawdzone 2026-12-19; VPS do sprawdzenia) |
| Intel compute-runtime (Linux) | [drivers.pl.md](drivers.pl.md) | driver | ✅ Atom |
| inZOI | [games/steam.pl.md](games/steam.pl.md) | Steam 2456740 | ✅ JSON wydarzeń / RSS |
| iRacing | [games/steam.pl.md](games/steam.pl.md) | Steam 266410 | ✅ JSON wydarzeń / RSS |
| Kingdom Come: Deliverance II | [games/steam.pl.md](games/steam.pl.md) | Steam 1771300 | ✅ JSON wydarzeń / RSS |
| Last Epoch | [games/steam.pl.md](games/steam.pl.md) | Steam 899770 | ✅ JSON wydarzeń / RSS |
| League of Legends | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ parseRiot (Beta 95be43f) |
| Left 4 Dead 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 550 | ✅ JSON wydarzeń / RSS |
| Legends of Runeterra | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `runeterra.rs` (Beta 169c1b2) |
| Lethal Company | [games/steam.pl.md](games/steam.pl.md) | Steam 1966720 | ✅ JSON wydarzeń / RSS |
| Lost Ark | [games/steam.pl.md](games/steam.pl.md) | Steam 1599340 | ✅ JSON wydarzeń / RSS |
| Lost Ark | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ `Settings.HtmlLists` (selektory w games/publishers.pl.md; 9 wpisów 2026-12-19) |
| lowcygier.pl | [tracked.pl.md](tracked.pl.md) | news / video | ✅ RSS (tylko z domu; VPS dostaje 403) |
| Mage Arena | [games/steam.pl.md](games/steam.pl.md) | Steam 3716600 | ✅ JSON wydarzeń / RSS |
| Manor Lords | [games/steam.pl.md](games/steam.pl.md) | Steam 1363080 | ✅ JSON wydarzeń / RSS |
| MapleStory | [games/steam.pl.md](games/steam.pl.md) | Steam 216150 | ✅ JSON wydarzeń / RSS |
| Marathon | [games/steam.pl.md](games/steam.pl.md) | Steam 3065800 | ✅ JSON wydarzeń / RSS |
| Marathon | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS/Atom |
| Marvel Rivals | [games/steam.pl.md](games/steam.pl.md) | Steam 2767030 | ✅ JSON wydarzeń / RSS |
| Mecha BREAK | [games/steam.pl.md](games/steam.pl.md) | Steam 2452280 | ✅ JSON wydarzeń / RSS |
| Mechabellum | [games/steam.pl.md](games/steam.pl.md) | Steam 669330 | ✅ JSON wydarzeń / RSS |
| Megabonk | [games/steam.pl.md](games/steam.pl.md) | Steam 3405340 | ✅ JSON wydarzeń / RSS |
| Mesa | [drivers.pl.md](drivers.pl.md) | driver | ✅ RSS/Atom |
| Microsoft Flight Simulator | [games/steam.pl.md](games/steam.pl.md) | Steam 2537590 | ✅ JSON wydarzeń / RSS |
| Minecraft Bedrock | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ JSON |
| Minecraft Java | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ JSON |
| Minion Masters | [games/steam.pl.md](games/steam.pl.md) | Steam 489520 | ✅ JSON wydarzeń / RSS |
| Mistfall Hunter | [games/steam.pl.md](games/steam.pl.md) | Steam 3282300 | ✅ JSON wydarzeń / RSS |
| Monster Hunter Wilds | [games/steam.pl.md](games/steam.pl.md) | Steam 2246340 | ✅ JSON wydarzeń / RSS |
| Mordhau | [games/steam.pl.md](games/steam.pl.md) | Steam 629760 | ✅ JSON wydarzeń / RSS |
| Mortal Kombat 1 | [games/steam.pl.md](games/steam.pl.md) | Steam 1971870 | ✅ JSON wydarzeń / RSS |
| Mount & Blade II: Bannerlord | [games/steam.pl.md](games/steam.pl.md) | Steam 261550 | ✅ JSON wydarzeń / RSS |
| NARAKA: BLADEPOINT | [games/steam.pl.md](games/steam.pl.md) | Steam 1203220 | ✅ JSON wydarzeń / RSS |
| New World: Aeternum | [games/steam.pl.md](games/steam.pl.md) | Steam 1063730 | ✅ JSON wydarzeń / RSS |
| No Man's Sky | [games/steam.pl.md](games/steam.pl.md) | Steam 275850 | ✅ JSON wydarzeń / RSS |
| No More Room in Hell 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 292000 | ✅ JSON wydarzeń / RSS |
| NVIDIA GeForce Game Ready | [drivers.pl.md](drivers.pl.md) | driver | ✅ adapter `nvidia.rs` (Beta 60dca95) |
| NVIDIA Linux x64 | [drivers.pl.md](drivers.pl.md) | driver | ✅ adapter `nvidia.rs` (Beta 60dca95) |
| NVIDIA Studio | [drivers.pl.md](drivers.pl.md) | driver | ✅ adapter `nvidia.rs` (Beta 60dca95) |
| OBS Studio | [game-dev.pl.md](game-dev.pl.md) | game dev | ✅ Atom |
| Old School RuneScape | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS/Atom |
| Ollama | [ai.pl.md](ai.pl.md) | AI tool | ✅ Atom |
| Once Human | [games/steam.pl.md](games/steam.pl.md) | Steam 2139460 | ✅ JSON wydarzeń / RSS |
| Onet Wiadomości | [tracked.pl.md](tracked.pl.md) | news / video | ✅ RSS |
| OpenAI API changelog | [ai.pl.md](ai.pl.md) | AI tool | ✅ adapter `md_changelog.rs` (Beta 541bb2c) |
| OpenAI models | [ai.pl.md](ai.pl.md) | AI tool | ✅ adapter `helpcenter.rs` (Beta 6b7f53f) |
| OpenAI news | [ai.pl.md](ai.pl.md) | AI tool | ✅ RSS/Atom |
| OpenClaw | [ai.pl.md](ai.pl.md) | AI tool | ✅ Atom |
| osu! | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `osu.rs` (Beta eea40b6) |
| Overwatch 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 2357570 | ✅ JSON wydarzeń / RSS |
| Overwatch 2 | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `overwatch.rs` (Beta 93f0af8) |
| Paladins | [games/steam.pl.md](games/steam.pl.md) | Steam 444090 | ✅ JSON wydarzeń / RSS |
| Palia | [games/steam.pl.md](games/steam.pl.md) | Steam 2707930 | ✅ JSON wydarzeń / RSS |
| Palworld | [games/steam.pl.md](games/steam.pl.md) | Steam 1623730 | ✅ JSON wydarzeń / RSS |
| Paralives | [games/steam.pl.md](games/steam.pl.md) | Steam 1118520 | ✅ JSON wydarzeń / RSS |
| Path of Exile | [games/steam.pl.md](games/steam.pl.md) | Steam 238960 | ✅ JSON wydarzeń / RSS |
| Path of Exile | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ `Settings.HtmlLists` (selektory w games/publishers.pl.md; 30 wpisów 2026-12-19) |
| Path of Exile 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 2694490 | ✅ JSON wydarzeń / RSS |
| Path of Exile 2 | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `poe2.rs` (Beta 4757674) |
| PAYDAY 3 | [games/steam.pl.md](games/steam.pl.md) | Steam 1272080 | ✅ JSON wydarzeń / RSS |
| PEAK | [games/steam.pl.md](games/steam.pl.md) | Steam 3527290 | ✅ JSON wydarzeń / RSS |
| Phantom Blade Zero | [games/steam.pl.md](games/steam.pl.md) | Steam 4115450 | ✅ JSON wydarzeń / RSS |
| Phasmophobia | [games/steam.pl.md](games/steam.pl.md) | Steam 739630 | ✅ JSON wydarzeń / RSS |
| Prime Gaming / Luna | [free-stuff.pl.md](free-stuff.pl.md) | free games | ❌ brak oficjalnego źródła; wiadomości o tym: [alerts.pl.md](alerts.pl.md) |
| Project Zomboid | [games/steam.pl.md](games/steam.pl.md) | Steam 108600 | ✅ JSON wydarzeń / RSS |
| PUBG: BATTLEGROUNDS | [games/steam.pl.md](games/steam.pl.md) | Steam 578080 | ✅ JSON wydarzeń / RSS |
| R.E.P.O. | [games/steam.pl.md](games/steam.pl.md) | Steam 3241660 | ✅ JSON wydarzeń / RSS |
| Raft | [games/steam.pl.md](games/steam.pl.md) | Steam 648800 | ✅ JSON wydarzeń / RSS |
| Rainbow Six Siege | [games/steam.pl.md](games/steam.pl.md) | Steam 359550 | ✅ JSON wydarzeń / RSS |
| Rainbow Six Siege | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `ubisoft_news.rs` (Beta 9e9a072) |
| Ready or Not | [games/steam.pl.md](games/steam.pl.md) | Steam 1144200 | ✅ JSON wydarzeń / RSS |
| Red Dead Redemption 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 1174180 | ✅ JSON wydarzeń / RSS |
| Red Dead Redemption 2 | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `rockstar.rs` (Beta f22fde4) |
| REMATCH | [games/steam.pl.md](games/steam.pl.md) | Steam 2138720 | ✅ JSON wydarzeń / RSS |
| RimWorld | [games/steam.pl.md](games/steam.pl.md) | Steam 294100 | ✅ JSON wydarzeń / RSS |
| Risk of Rain 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 632360 | ✅ JSON wydarzeń / RSS |
| RoadCraft | [games/steam.pl.md](games/steam.pl.md) | Steam 2104890 | ✅ JSON wydarzeń / RSS |
| Roblox | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS/Atom |
| Roblox | [game-dev.pl.md](game-dev.pl.md) | game dev | ✅ RSS/Atom |
| Rocket League | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `epic_news.rs` (Beta 234d147) |
| RuneScape | [games/steam.pl.md](games/steam.pl.md) | Steam 1343400 | ✅ JSON wydarzeń / RSS |
| RuneScape | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS/Atom |
| RuneScape: Dragonwilds | [games/steam.pl.md](games/steam.pl.md) | Steam 1374490 | ✅ JSON wydarzeń / RSS |
| Rust | [games/steam.pl.md](games/steam.pl.md) | Steam 252490 | ✅ JSON wydarzeń / RSS |
| s&box | [game-dev.pl.md](game-dev.pl.md) | game dev | ✅ RSS/Atom |
| s&box | [games/steam.pl.md](games/steam.pl.md) | Steam 590830 | ✅ JSON wydarzeń / RSS |
| S.T.A.L.K.E.R. 2: Heart of Chornobyl | [games/steam.pl.md](games/steam.pl.md) | Steam 1643320 | ✅ JSON wydarzeń / RSS |
| SAND: Raiders of Sophie | [games/steam.pl.md](games/steam.pl.md) | Steam 1431300 | ✅ JSON wydarzeń / RSS |
| Satisfactory | [games/steam.pl.md](games/steam.pl.md) | Steam 526870 | ✅ JSON wydarzeń / RSS |
| Schedule I | [games/steam.pl.md](games/steam.pl.md) | Steam 3164500 | ✅ JSON wydarzeń / RSS |
| Scrap Mechanic | [games/steam.pl.md](games/steam.pl.md) | Steam 387990 | ✅ JSON wydarzeń / RSS |
| SCUM | [games/steam.pl.md](games/steam.pl.md) | Steam 513710 | ✅ JSON wydarzeń / RSS |
| Sea of Thieves | [games/steam.pl.md](games/steam.pl.md) | Steam 1172620 | ✅ JSON wydarzeń / RSS |
| Sid Meier's Civilization VII | [games/steam.pl.md](games/steam.pl.md) | Steam 1295660 | ✅ JSON wydarzeń / RSS |
| Sins of a Solar Empire II | [games/steam.pl.md](games/steam.pl.md) | Steam 1575940 | ✅ JSON wydarzeń / RSS |
| skate | [games/steam.pl.md](games/steam.pl.md) | Steam 3354750 | ✅ JSON wydarzeń / RSS |
| Skull and Bones | [games/steam.pl.md](games/steam.pl.md) | Steam 2853730 | ✅ JSON wydarzeń / RSS |
| Slay the Spire 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 2868840 | ✅ JSON wydarzeń / RSS |
| SMITE 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 2437170 | ✅ JSON wydarzeń / RSS |
| Sons Of The Forest | [games/steam.pl.md](games/steam.pl.md) | Steam 1326470 | ✅ JSON wydarzeń / RSS |
| Space Engineers | [games/steam.pl.md](games/steam.pl.md) | Steam 244850 | ✅ JSON wydarzeń / RSS |
| Splitgate 2 | [games/publishers.pl.md](games/publishers.pl.md) | publisher | 🔧 znaleziony `_payload.json` Nuxta (potrzebny dekoder); studio opublikowało podsumowanie końca gry 2026-12-15; Steam działa |
| Splitgate 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 2918300 | ✅ JSON wydarzeń / RSS |
| Squad | [games/steam.pl.md](games/steam.pl.md) | Steam 393380 | ✅ JSON wydarzeń / RSS |
| STALZONE | [games/steam.pl.md](games/steam.pl.md) | Steam 1818450 | ✅ JSON wydarzeń / RSS |
| Star Citizen | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS statusu, filtr `Live Deployment` (268 wpisów 2026-12-19) |
| Star Trek Online | [games/steam.pl.md](games/steam.pl.md) | Steam 9900 | ✅ JSON wydarzeń / RSS |
| STAR WARS: The Old Republic | [games/steam.pl.md](games/steam.pl.md) | Steam 1286830 | ✅ JSON wydarzeń / RSS |
| StarCraft II | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| Stardew Valley | [games/steam.pl.md](games/steam.pl.md) | Steam 413150 | ✅ JSON wydarzeń / RSS |
| Starfield | [games/steam.pl.md](games/steam.pl.md) | Steam 1716740 | ✅ JSON wydarzeń / RSS |
| StarRupture | [games/steam.pl.md](games/steam.pl.md) | Steam 1631270 | ✅ JSON wydarzeń / RSS |
| Starship Troopers: Extermination | [games/steam.pl.md](games/steam.pl.md) | Steam 1268750 | ✅ JSON wydarzeń / RSS |
| Steam Deck | [games/steam.pl.md](games/steam.pl.md) | Steam 1675200 | ✅ JSON wydarzeń / RSS |
| Steam News | [games/steam.pl.md](games/steam.pl.md) | Steam 593110 | ✅ JSON wydarzeń / RSS |
| Steam: free to keep | [free-stuff.pl.md](free-stuff.pl.md) | free games | ✅ parseFreeGames (Beta 95be43f) |
| Steam: free weekend | [free-stuff.pl.md](free-stuff.pl.md) | free games | ✅ każdej gry: `steampics://free` (Beta 801a458); wybranych gier: `IStoreBrowseService/GetItems` z ich appid (Beta c3d1491) |
| Steam: duże zapowiedzi, nowe gry studia, wydawcy albo serii, nowe dodatki do gry | [games/steam.pl.md](games/steam.pl.md#na-co-steam-odpowiada-bez-klucza) | Steam | ✅ strony sklepu z `#new` (Beta 715f335, a768da2) |
| Steam: wyprzedaże i oferty, które Valve pokazuje graczom | [games/steam.pl.md](games/steam.pl.md#na-co-steam-odpowiada-bez-klucza) | Steam | ✅ komunikaty klienta i okazje ze strony głównej (Beta 40c448d, e206973) |
| Steam: przeceny i premiery gier z listy życzeń | [games/steam.pl.md](games/steam.pl.md#na-co-steam-odpowiada-bez-klucza) | Steam | ✅ strona listy życzeń, także z adresem z jej przycisku „Udostępnij” (Beta 8650395) |
| Steam: bestsellery i najczęściej grane gry tygodnia | [games/steam.pl.md](games/steam.pl.md#na-co-steam-odpowiada-bez-klucza) | Steam | ✅ `store.steampowered.com/charts/…` (Beta 40c448d, 12d8218) |
| Steam: co zmieniło się w każdym buildzie CS2, Dota 2, Deadlocka | [games/steam.pl.md](games/steam.pl.md#gametracking-zmiany-plików-w-grach-valve) | SteamDB na GitHubie | ✅ komentarze do commitów (Beta 889d20c) |
| Stellaris | [games/steam.pl.md](games/steam.pl.md) | Steam 281990 | ✅ JSON wydarzeń / RSS |
| Subnautica 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 1962700 | ✅ JSON wydarzeń / RSS |
| Subnautica: Below Zero | [games/steam.pl.md](games/steam.pl.md) | Steam 848450 | ✅ JSON wydarzeń / RSS |
| Sunkenland | [games/steam.pl.md](games/steam.pl.md) | Steam 2080690 | ✅ JSON wydarzeń / RSS |
| Supermarket Simulator | [games/steam.pl.md](games/steam.pl.md) | Steam 2670630 | ✅ JSON wydarzeń / RSS |
| SUPERVIVE | [games/steam.pl.md](games/steam.pl.md) | Steam 1283700 | ✅ JSON wydarzeń / RSS |
| Team Fortress 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 440 | ✅ JSON wydarzeń / RSS |
| Teamfight Tactics | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ parseRiot (Beta 95be43f) |
| Tekken 8 | [games/steam.pl.md](games/steam.pl.md) | Steam 1778820 | ✅ JSON wydarzeń / RSS |
| Terraria | [games/steam.pl.md](games/steam.pl.md) | Steam 105600 | ✅ JSON wydarzeń / RSS |
| The Blood of Dawnwalker | [games/steam.pl.md](games/steam.pl.md) | Steam 3751260 | ✅ JSON wydarzeń / RSS |
| The Division 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 2221490 | ✅ JSON wydarzeń / RSS |
| THE FINALS | [games/steam.pl.md](games/steam.pl.md) | Steam 2073850 | ✅ JSON wydarzeń / RSS |
| The First Descendant | [games/steam.pl.md](games/steam.pl.md) | Steam 2074920 | ✅ JSON wydarzeń / RSS |
| The Isle | [games/steam.pl.md](games/steam.pl.md) | Steam 376210 | ✅ JSON wydarzeń / RSS |
| The Outlast Trials | [games/steam.pl.md](games/steam.pl.md) | Steam 1304930 | ✅ JSON wydarzeń / RSS |
| The Riftbreaker | [games/steam.pl.md](games/steam.pl.md) | Steam 780310 | ✅ JSON wydarzeń / RSS |
| The Sims 4 | [games/steam.pl.md](games/steam.pl.md) | Steam 1222670 | ✅ JSON wydarzeń / RSS |
| THRONE AND LIBERTY | [games/steam.pl.md](games/steam.pl.md) | Steam 2429640 | ✅ JSON wydarzeń / RSS |
| Total War: WARHAMMER III | [games/steam.pl.md](games/steam.pl.md) | Steam 1142710 | ✅ JSON wydarzeń / RSS |
| Ubisoft / EA freebies | [free-stuff.pl.md](free-stuff.pl.md) | free games | ❌ brak oficjalnego źródła |
| Unity | [game-dev.pl.md](game-dev.pl.md) | game dev | ✅ adapter `unity.rs` (Beta 20128d9) |
| Unreal Engine | [game-dev.pl.md](game-dev.pl.md) | game dev | ✅ RSS |
| Unturned | [games/steam.pl.md](games/steam.pl.md) | Steam 304930 | ✅ JSON wydarzeń / RSS |
| V Rising | [games/steam.pl.md](games/steam.pl.md) | Steam 1604030 | ✅ JSON wydarzeń / RSS |
| Valheim | [games/steam.pl.md](games/steam.pl.md) | Steam 892970 | ✅ JSON wydarzeń / RSS |
| Valorant | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ parseRiot (Beta 95be43f) |
| Vermintide 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 552500 | ✅ JSON wydarzeń / RSS |
| Victoria 3 | [games/steam.pl.md](games/steam.pl.md) | Steam 529340 | ✅ JSON wydarzeń / RSS |
| VRChat | [games/steam.pl.md](games/steam.pl.md) | Steam 438100 | ✅ JSON wydarzeń / RSS |
| War Thunder | [games/steam.pl.md](games/steam.pl.md) | Steam 236390 | ✅ JSON wydarzeń / RSS |
| War Thunder | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ `Settings.HtmlLists` (selektory w games/publishers.pl.md; 12 wpisów 2026-12-19) |
| WARDOGS | [games/steam.pl.md](games/steam.pl.md) | Steam 1867240 | ✅ JSON wydarzeń / RSS |
| Warframe | [games/steam.pl.md](games/steam.pl.md) | Steam 230410 | ✅ JSON wydarzeń / RSS |
| Warhammer 40,000: Darktide | [games/steam.pl.md](games/steam.pl.md) | Steam 1361210 | ✅ JSON wydarzeń / RSS |
| Warhammer 40,000: Space Marine 2 | [games/steam.pl.md](games/steam.pl.md) | Steam 2183900 | ✅ JSON wydarzeń / RSS |
| Where Winds Meet | [games/steam.pl.md](games/steam.pl.md) | Steam 3564740 | ✅ JSON wydarzeń / RSS |
| Windrose | [games/steam.pl.md](games/steam.pl.md) | Steam 3041230 | ✅ JSON wydarzeń / RSS |
| World of Tanks | [games/steam.pl.md](games/steam.pl.md) | Steam 1407200 | ✅ JSON wydarzeń / RSS |
| World of Tanks | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS/Atom |
| World of Warcraft (+ Classic) | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `blizzard.rs` (Beta 40a4c59) |
| World of Warships | [games/steam.pl.md](games/steam.pl.md) | Steam 552990 | ✅ JSON wydarzeń / RSS |
| World of Warships | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ RSS/Atom |
| Wuthering Waves | [games/steam.pl.md](games/steam.pl.md) | Steam 3513350 | ✅ JSON wydarzeń / RSS |
| Wuthering Waves | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `kuro.rs` (Beta 8a76739) |
| Xbox PC Game Pass | [free-stuff.pl.md](free-stuff.pl.md) | free games | ✅ adapter `gamepass.rs` (Beta 605482f): listy Recently added, Coming to Game Pass, Leaving soon, EA Play Games (sprawdzone 18.12) |
| YouTube channels (4) | [tracked.pl.md](tracked.pl.md) | news / video | ✅ Atom |
| Yu-Gi-Oh! Master Duel | [games/steam.pl.md](games/steam.pl.md) | Steam 1449850 | ✅ JSON wydarzeń / RSS |
| Zenless Zone Zero | [games/steam.pl.md](games/steam.pl.md) | Steam 4162040 | ✅ JSON wydarzeń / RSS |
| Zenless Zone Zero | [games/publishers.pl.md](games/publishers.pl.md) | publisher | ✅ adapter `hoyoverse.rs` (Beta 5851e74) |
