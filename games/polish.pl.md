# Newsy z gier po polsku

[← Spis](../README.pl.md) · [English](polish.md)

Które studia same piszą swoje newsy po polsku i pod jakim adresem. Sprawdzone **2026-12-25** XFeederem (Beta): każda lista przeczytana po angielsku i po polsku i porównana pole po polu. „Po polsku” to liczba wpisów listy, które mają tam własny tytuł; reszta także na polskiej liście jest po angielsku.

## Steam: jedna linijka na wszystkie gry

Steam podaje newsy gry w języku, o który się go poprosi, o ile studio je przetłumaczyło. XFeeder o to prosi:

- **wszystkie gry i grupy naraz** (Beta ae478a5): `"Settings": { "SteamLanguage": "polish" }`. Adresy zostają bez zmian.
- **jedna gra**: `?l=polish` na końcu jej adresu RSS, `https://store.steampowered.com/feeds/news/app/730/?l=polish`, albo `lang_list=12` w adresie wydarzeń sklepu (12 to polski, 0 to angielski).

Z 203 gier z [steam.pl.md](steam.pl.md) 49 miało po polsku część z dziesięciu najnowszych wpisów, 25 co najmniej połowę, 17 dziewięć albo dziesięć. Pozostałe przychodzą po angielsku, jak dotąd. We wszystkich 203 wpisy, ich linki i daty są w obu językach te same, więc po zmianie języka nic nie idzie drugi raz.

| Gra | AppID | Z dziesięciu najnowszych |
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

Mniej niż połowa: For Honor (4), Half-Life: Alyx (4), inZOI (4), The First Descendant (4), Battlefield 6 (3), How to Fish (3), Sins of a Solar Empire II (3), Arma Reforger (2), Borderlands 4 (2), DayZ (2), Half-Life 2 (2), Risk of Rain 2 (2), Sid Meier's Civilization VII (2), Subnautica 2 (2), Conan Exiles (1), ELDEN RING NIGHTREIGN (1), Europa Universalis V (1), Half-Life (1), HELLDIVERS 2 (1), Skull and Bones (1), Stellaris (1), SUPERVIVE (1), The Division 2 (1), Windrose (1).

Grupy samego Steama z newsami po polsku: 27766192 (klient Steama), 4145017, 39049601, 32989758; bez 4397053 (beta klienta). Adres: `https://store.steampowered.com/feeds/news/group/<numer>?l=polish`.

**ETag a język**: Steam odpowiada `304 Not Modified` na `ETag` angielskiej odpowiedzi także wtedy, gdy pyta się o polską. Program, który zmienia język, musi raz zapytać bez niego.

## Własne listy wydawców

| Gra | Adres | Po polsku | Najnowszy | Uwaga |
|---|---|---|---|---|
| Cyberpunk 2077 | `https://www.cyberpunk.net/pl/news/` | 17/17 | 2026-12-20 | strona czytana po linkach, sprawdzona 2026-12-26 (Beta 960c03f, [pages.pl.md](../pages.pl.md)) |
| Wiedźmin 3 i 4 | `https://www.thewitcher.com/pl/news#links` | 12/12 | 2026-12-20 | tak samo |
| Wild Rift | `https://wildrift.leagueoflegends.com/pl-pl/news/#links` | 7/7 | 2026-12-23 | tak samo |
| League of Legends: patch notes | `https://www.leagueoflegends.com/pl-pl/news/tags/patch-notes/` | 29/30 | 2026-12-08 | — |
| League of Legends: wszystkie newsy | `https://www.leagueoflegends.com/pl-pl/news/` | 30/30 | 2026-12-18 | — |
| Teamfight Tactics | `https://teamfighttactics.leagueoflegends.com/pl-pl/news/tags/patch-notes/` | 30/30 | 2026-12-15 | — |
| Valorant | `https://playvalorant.com/pl-pl/news/tags/patch-notes/` | 30/30 | 2026-12-01 | — |
| Legends of Runeterra | `https://playruneterra.com/api/articles?locale=pl-pl&offset=0&limit=10` | 10/10 | 2026-12-01 | — |
| Diablo IV | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt795c314400d7ded9` | 24/24 | 2026-12-17 | — |
| Diablo III | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt2031aef34200656d` | 18/18 | 2026-12-23 | — |
| Diablo II: Resurrected | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt54fbd3787a705054` | 19/19 | 2026-12-10 | — |
| Diablo Immortal | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt525c436e4a1b0a97` | 24/24 | 2026-12-01 | — |
| Heroes of the Storm | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt2e50e1521bb84dc6` | 21/21 | 2026-11-23 | — |
| StarCraft II | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=bltede2389c0a8885aa` | 21/21 | 2026-10-07 | — |
| World of Warcraft | `https://news.blizzard.com/pl-pl/api/news/blizzard?feedCxpProductIds%5B%5D=blt2caca37e42f19839` | 18/18 | 2026-06-02 | nic od czerwca: po patch notes lepiej wziąć listę angielską |
| Overwatch 2 | `https://overwatch.blizzard.com/pl-pl/news/patch-notes/` | 7/7 | 2026-12-23 | — |
| Hearthstone | `https://hearthstone.blizzard.com/pl-pl/api/blog/articleList/?page=1&pageSize=12` | 12/12 | 2026-12-18 | — |
| Apex Legends | `https://www.ea.com/pl/games/apex-legends/apex-legends/news?type=game-updates` | 14/14 | 2026-12-03 | — |
| Battlefield 6 | `https://www.ea.com/pl/games/battlefield/battlefield-6/news` | 13/14 | 2026-12-22 | — |
| The Sims 4 | `https://www.ea.com/pl/games/the-sims/the-sims-4/news` | 12/14 | 2026-12-16 | — |
| EA SPORTS FC 27 | `https://www.ea.com/pl/games/ea-sports-fc/fc-27/news` | 10/14 | 2026-12-18 | — |
| The Division 2 | `https://www.ubisoft.com/pl-pl/game/the-division/the-division-2/news-updates` | 3/6 | 2026-12-17 | — |
| For Honor | `https://www.ubisoft.com/pl-pl/game/for-honor/news-updates` | 3/5 | 2026-12-10 | patch notes po angielsku |
| Rainbow Six Siege | `https://www.ubisoft.com/pl-pl/game/rainbow-six/siege/news-updates` | 3/7 | 2026-12-22 | — |
| GTA Online | `https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22pl_pl%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D` | 10/10 | 2026-12-10 | Red Dead Online: `tagId%3A736`; inne gry: [publishers.pl.md](publishers.pl.md). Linki prowadzą do polskich stron (Beta f9f8d4a) |
| Fortnite | `https://www.fortnite.com/news.data?lang=pl` | 13/13 | 2026-12-17 | z datami od Bety 80f50a3 |
| Fall Guys | `https://www.fallguys.com/news?lang=pl` | 18/20 | 2026-03-10 | — |
| Destiny 2, Marathon | `https://www.bungie.net/pl/rss/News` | 24/25 | 2026-12-16 | RSS |
| World of Tanks | `https://worldoftanks.eu/pl/rss/news/` | 20/20 | 2026-12-24 | RSS; same aktualizacje: `https://worldoftanks.eu/pl/rss/news/updates/` |
| World of Warships | `https://worldofwarships.eu/pl/rss/news/` | 49/50 | 2026-12-24 | RSS |
| War Thunder | `https://warthunder.com/pl/game/changelog/` | 12/12 | 2026-12-24 | potrzebuje wpisu `HtmlLists` z [publishers.pl.md](publishers.pl.md) z `/pl/` zamiast `/en/` |

Lista pod innym adresem to dla XFeedera nowe źródło: to, co jest w niej przy pierwszym sprawdzeniu, liczy się jako widziane, nic nie idzie drugi raz.

`FullText: true` bierze cały polski artykuł Riotu, Blizzarda, EA, Ubisoftu i Fall Guys, tak samo jak angielski.

## Sklepy i abonamenty

- **Game Pass** ([free-stuff.pl.md](../free-stuff.pl.md)): `language=pl-pl` w adresie listy. Nazwy zostają, jakie są, a o czym jest gra, stoi po polsku (Beta e8ad9cc).
- **Sklep Steama** (nowości, przeceny, listy przebojów, lista życzeń): po polsku z `SteamLanguage` albo `l=polish`, a sam z siebie, gdy `Settings.Language` to `"pl"` (Beta 24482fc).

## Bez polskiej wersji albo nie do odczytania

| Źródło | Co było 2026-12-25 |
|---|---|
| HoYoverse (Genshin Impact, Honkai: Star Rail, Zenless Zone Zero) | `sLangKey=pl-pl` daje pustą listę |
| Xbox Wire | `news.xbox.com/pl-pl/feed/`: 404 |
| Minecraft | feed społeczności pod `pl-pl` jest po hiszpańsku; strona z artykułami nie daje programowi żadnej listy, także po angielsku |
| GOG | `gog.com/pl/news`: te same angielskie wpisy |
| NVIDIA GeForce, Diablo Immortal (ich własne strony) | strony nie dają programowi żadnej listy, w żadnym z tych języków. Diablo Immortal jest na liście Blizzarda powyżej |
| Rocket League, newsy Epic Games Store | odpowiadają stąd 403: niesprawdzone |

Poza grami: `https://blog.google/intl/pl-pl/rss/` i `https://news.samsung.com/pl/feed` są aktualne i po polsku; `https://news.microsoft.com/pl-pl/feed/` nie ma niczego od maja 2025.
