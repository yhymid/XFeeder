# Gry: źródła wydawców (spoza Steama albo lepsze niż Steam)

[← Spis](../README.pl.md) · [English](publishers.md)

Sprawdzone **2026-11-23** zwykłymi publicznymi zapytaniami GET, bez logowania. „Oficjalne” znaczy, że dane trzyma wydawca. Jeśli to nie prawdziwy feed RSS/Atom, to nadal **nieudokumentowany backend strony**, który może zmienić kształt, więc każde pole czytaj ostrożnie.

Legenda formatów:
- **RSS / Atom**: XFeeder czyta to już dziś; najwyżej trzeba wpisu w `Filters`.
- **JSON**: zwykły endpoint JSON; wymaga adaptera.
- **NEXT**: JSON wewnątrz `<script id="__NEXT_DATA__">` w HTML; wymaga adaptera.
- **HTML**: lista w HTML renderowanym po stronie serwera; wymaga selektorów CSS.
- **Steam**: zobacz [steam.pl.md](steam.pl.md).

## Podsumowanie

| Gra | Najlepsze oficjalne źródło | Format | Filtr patchy | Stan | Zapasowe |
|---|---|---|---|---|---|
| League of Legends | https://www.leagueoflegends.com/en-us/news/tags/patch-notes/ | NEXT | strona to już same patch notes | ✅ 200 | — (bez RSS: `/rss.xml` 404) |
| Teamfight Tactics | https://teamfighttactics.leagueoflegends.com/en-us/news/tags/patch-notes/ | NEXT | odrzucić `action.type = youtube_video` | ✅ 200 | `/en-us/news/game-updates/` |
| Valorant | https://playvalorant.com/en-us/news/tags/patch-notes/ | NEXT | strona tagu | ✅ 200 | — |
| Legends of Runeterra | https://playruneterra.com/api/articles?locale=en-us&offset=0&limit=10 (API, które wczytuje strona newsów w JS) | JSON | tag `Patch Notes` (kategoria) | ✅ 200 (2026-12-19), `runeterra.rs` (Beta 169c1b2) | — |
| World of Warcraft (+ Classic) | https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=blt2caca37e42f19839 | JSON | tytuł `/hotfix\|patch notes/i`; Classic = tytuł zawiera `Classic` | ✅ 200 | — |
| Overwatch 2 | https://overwatch.blizzard.com/en-us/news/patch-notes/ | HTML | każdy `h3.PatchNotes-patchTitle`; kotwica `id="patch-YYYY-MM-DD"` | ✅ 200 | Steam 2357570 |
| Hearthstone | https://hearthstone.blizzard.com/en-us/api/blog/articleList/?page=1&pageSize=12 | JSON (pełna treść HTML; data = `publish` w ms epoki, `created_at` to czas szkicu, 7–39 dni wcześniej; link do artykułu = `defaultUrl`; obrazek = `thumbnail.url`) | `tags` zawiera `patch` albo tytuł `/patch notes/i` | ✅ 200 | Blizzard API `blt5cfc6affa3ca0638` |
| Diablo IV | https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=blt795c314400d7ded9 | JSON | tytuł `/patch notes/i` (także PTR) | ✅ 200 | Steam 2344520 |
| Diablo III | …`feedCxpProductIds%5B%5D=blt2031aef34200656d` | JSON | **trzeba** sprawdzić `cxpProduct.title == "Diablo III"` (feed miesza z D4) | ✅ 200 | — |
| Diablo II: Resurrected | …`feedCxpProductIds%5B%5D=blt54fbd3787a705054` | JSON | tytuł `/patch notes/i` | ID znalezione, feed nietestowany | — |
| Diablo Immortal | …`feedCxpProductIds%5B%5D=blt525c436e4a1b0a97` | JSON | tytuł `/patch notes/i` | ID znalezione, feed nietestowany | — |
| StarCraft II | …`feedCxpProductIds%5B%5D=bltede2389c0a8885aa` | JSON | tytuł `/patch notes/i` | ✅ 200 | — |
| Heroes of the Storm | …`feedCxpProductIds%5B%5D=blt2e50e1521bb84dc6` | JSON | tytuł `/patch notes/i` | ✅ 200 | — |
| Minecraft Java | https://launchercontent.mojang.com/v2/javaPatchNotes.json | JSON | `type` = `release` / `snapshot` | ✅ 200 | `v2/news.json` |
| Minecraft Bedrock | https://launchercontent.mojang.com/v2/bedrockPatchNotes.json | JSON | wszystkie wpisy; `patchNoteType` (czasem brak) | ✅ 200 | `v2/news.json` (`newsType` zawiera `Bedrock`) |
| Genshin Impact | https://sg-public-api-static.hoyoverse.com/content_v2_user/app/a1b1f9d3315447cc/getContentList?iAppId=32&iChanId=397&iPageSize=10&iPage=1&sLangKey=en-us | JSON | kanał 397 = Updates; tytuł `/Update Details\|Maintenance/` | ✅ 200 | oficjalne konto na HoYoLAB (niżej) |
| Honkai: Star Rail | https://sg-public-api-static.hoyoverse.com/content_v2_user/app/113fe6d3b4514cdd/getContentList?iPage=1&iPageSize=10&sLangKey=en-us&isPreview=0&iChanId=250 | JSON | kanał 250 = komunikaty; tytuł `/Update Details/` | ✅ 200 | `iChanId=248` = wszystkie newsy |
| Zenless Zone Zero | https://sg-public-api-static.hoyoverse.com/content_v2_user/app/3e9196a4b9274bd7/getContentList?iPageSize=5&iPage=1&sLangKey=en-us&iChanId=296 | JSON | kanał 296 = Notices; tytuł `/Update Announcement/` | ✅ 200 (2026-12-18, 468 wpisów) | Steam 4162040 |
| Wuthering Waves | https://hw-media-cdn-mingchao.kurogame.com/akiwebsite/website2.0/json/G152/en/ArticleMenu.json | JSON (całe archiwum, nieposortowane) | tytuł `/Patch Notes/` | ✅ 200 | Steam 3513350 |
| GTA V / GTA Online | https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22en_us%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D (API GraphQL Newswire, GET; `tagId` 702 GTA Online, 591 GTA V, 666 GTA VI) | JSON | niepotrzebny (jeden tag na adres) | ✅ 200 (2026-12-18) | Steam 271590 (powiela Newswire, czasem dzień później), Enhanced 3240220 |
| Red Dead Redemption 2 | to samo API z `tagId%3A736` (Red Dead Online) albo `tagId%3A40` (Red Dead Redemption) | JSON | niepotrzebny | ✅ 200 (2026-12-18) | Steam 1174180 |
| Apex Legends | https://www.ea.com/games/apex-legends/apex-legends/news?type=game-updates | NEXT | tytuł `/patch notes\|latest update/i` | ✅ 200, `ea_news.rs` (Beta c852a18; 14 wpisów 2026-12-19) | **Steam 1172470 jest lepszy** (posty „Latest Update”) |
| EA SPORTS FC | https://www.ea.com/games/ea-sports-fc/fc-27/news (**slug zmienia się co roku**) | NEXT | tytuł `/Title Update\|Pitch Notes/i` | ✅ 200, `ea_news.rs` (Beta c852a18; 14 wpisów 2026-12-19) | Steam 4080220 (FC 27) |
| Call of Duty / Warzone | https://www.callofduty.com/patchnotes | HTML | linki `/patchnotes/YYYY/MM/<slug>` | ✅ 200, `Settings.HtmlLists` (selektory niżej; 38 wpisów 2026-12-19) | — (strony to żywe dokumenty) |
| Rainbow Six Siege | https://www.ubisoft.com/en-us/game/rainbow-six/siege/news-updates | HTML + `window.__PRELOADED_STATE__` | tytuł `/patch notes/i` | ✅ 200, `ubisoft_news.rs` (Beta 9e9a072; 7 wpisów 2026-12-19; też każda strona `…/news-updates`, np. The Division 2) | Steam 359550 |
| Fortnite | https://www.fortnite.com/news.data?lang=en-US (bliźniacza strona danych; strony tagów `/news/tag/<tag>.data`) | JSON (turbo-stream React Routera) | heurystyki na tytule albo strona tagu; Epic rzadko publikuje teraz patch notes | ✅ 200 w przeglądarce w chmurze (2026-12-18; strona HTML dała 403 dla UA Chrome z domu 2026-11-23, nie sprawdzano ponownie) | RSS statusu https://status.epicgames.com/history.rss (tylko awarie) |
| Rocket League | https://www.rocketleague.com/news.data?lang=en (bliźniacza strona danych) | JSON (turbo-stream React Routera) | tytuł `/Patch Notes/` (artykuły nie mają tagów) | ✅ 200 (2026-12-18) w przeglądarce; **403 dla własnego klienta XFeedera (2026-12-19): potrzebny Scrapling** | — |
| Fall Guys | https://www.fallguys.com/news?lang=en-US | NEXT (bez bliźniaczego `.data`: 404 2026-12-18) | tytuł `/update/i` | ✅ 200, `epic_news.rs` (Beta 25d560f; 20 wpisów 2026-12-19) | — (rzadkie posty) |
| Destiny 2 | https://www.bungie.net/en/rss/News | **RSS** | tytuł `^Destiny 2 (Update\|Hotfix)` (feed miesza z Marathonem) | ✅ 200 | Steam 1085660 |
| Marathon | https://www.bungie.net/en/rss/News | **RSS** | tytuł zawiera `Marathon` | ✅ 200 | Steam 3065800 |
| Path of Exile | https://www.pathofexile.com/forum/view-forum/patch-notes | HTML | całe forum = patch notes | ✅ 200 | Steam 238960; https://www.pathofexile.com/news/rss (ogłoszenia) |
| Path of Exile 2 | https://pathofexile2.com/community/patch-notes | JSON (lista za stroną) | tag strony: `patch-notes`; newsy: https://pathofexile2.com/community/announcement | ✅ 200, `poe2.rs` (Beta 4757674; po 20 wpisów z całym tekstem 2026-12-25) | Steam 2694490 |
| RuneScape | https://secure.runescape.com/m=news/latest_news.rss | **RSS** | `category = Game Updates` | ✅ 200 | — |
| Old School RuneScape | https://secure.runescape.com/m=news/latest_news.rss?oldschool=true | **RSS** | `category = Game Updates` | ✅ 200 | — |
| osu! | https://osu.ppy.sh/home/changelog?stream=lazer (wyślij `Accept: application/json`; w 3.1 i z IP centrum danych także uczciwy User-Agent, który Beta od 8185b48 wysyła sama (sprawdzone 2026-12-23: 21 wpisów bez żadnego ustawienia): `"Settings": { "RequestHeaders": { "https://osu.ppy.sh/": { "User-Agent": "XFeeder (+https://github.com/yhymid/XFeeder)", "Accept": "application/json" } } }`) | JSON | `stream` = lazer / stable40 / web | ✅ 200 (2026-12-19 z maszyny w chmurze: domyślny przeglądarkowy UA XFeedera dostał 403 od Cloudflare nawet z nagłówkiem Accept, jego własny UA 200: 21 buildów; Atom newsów 20 wpisów) | Atom newsów https://osu.ppy.sh/home/news?format=atom; API v2 = 403 Cloudflare |
| Roblox | https://devforum.roblox.com/c/updates/release-notes/62.rss | **RSS** | tytuł `^Release Notes for \d+` | ✅ 200 | `/c/updates/announcements/36.rss` |
| Star Citizen | https://status.robertsspaceindustries.com/index.xml (RSS strony statusu; feedu patch notes nie ma: RSS comm-linków zwraca HTML) | RSS | `"Filters": { "Include": ["/Live Deployment/"] }` (wdrożenie = patch na serwerach) | ✅ 200 (2026-12-19, `xfeeder preview`: 268 wpisów, parser `parseXML`) | — |
| Elder Scrolls Online | https://www.elderscrollsonline.com/en-us/rss/news | **RSS** | tytuł `/Patch Notes/` | ✅ 200 | Steam 306130 (feed forum jest za Cloudflare) |
| Guild Wars 2 | https://en-forum.guildwars2.com/forum/6-game-release-notes.xml/ | **RSS** | całe forum = notatki aktualizacji | ✅ 200 z domu; ❌ **403 z VPS-a XFeedera** („Request not allowed from this Internet Service Provider”, każdy UA, 2026-11-23) | na serwerze: **Steam 1284210**; https://api.guildwars2.com/v2/build (zmiana id buildu = patch, 200 z VPS-a) |
| Guild Wars 2 (wiki, wszystkie aktualizacje) | https://wiki.guildwars2.com/index.php?title=Special:Ask&q=%5B%5BHas+context%3A%3AGame+update%5D%5D&sort=Has+release+date&order=desc&limit=10&p%5Bformat%5D=feed&p%5Btype%5D=atom&p%5Bpage%5D=full | **Atom** | jeden wpis na stronę `Game updates/YYYY-MM-DD`, wydania **i hotfixy**, pełny tekst | ✅ 200 z domu (2026-11-26); jeszcze nietestowane z VPS-a. Oficjalne wiki utrzymywane przez ArenaNet, bez Cloudflare. Strony piszą wolontariusze, od <1 h do ~1,5 dnia po aktualizacji; `updated` zmienia się przy każdej edycji (odsiewaj po id); tekst ma bloki `<style>` i ramkę Previous/Next. robots.txt zabrania crawlerom Special:Ask: sprawdzaj delikatnie (30–60 min). | RSS forum powyżej |
| Black Desert | oficjalna strona za blokadą Incapsula | — | — | ❌ | **Steam 582660** |
| Lost Ark | https://www.playlostark.com/en-us/news | HTML | slug kończy się na `-release-notes` | ✅ 200 | **Steam 1599340 jest lepszy** |
| World of Tanks | https://worldoftanks.eu/en/rss/news/ | **RSS** | `category = Updates` | ✅ 200 | `.com` / `.asia` hosts |
| World of Warships | https://worldofwarships.eu/en/rss/news/ | **RSS** | `category = Game Updates` (+ `Work in Progress` = blog deweloperski) | ✅ 200 | — |
| Final Fantasy XIV | https://na.finalfantasyxiv.com/lodestone/news/news.xml | **Atom** | `category = Updates` (+ Maintenance) | ✅ 200 | `topics.xml` (duże „Patch X.Y Notes”) |
| War Thunder | https://warthunder.com/en/game/changelog/ | HTML | cała strona = changelog | ✅ 200 | Steam 236390 |
| Escape from Tarkov | strona to aplikacja JS, bez feedu (ponownie sprawdzone 2026-11-23: `/news` nie ma linków w HTML, `/rss` 404; 2026-12-19 z maszyny w chmurze każda strona odpowiada 403 „Your IP has been temporarily blocked”, więc nie dało się podejrzeć jej zapytań) | — | — | ❌ | **Steam 3932890** |
| Hytale | https://hytale.com/rss.xml | **RSS** | tytuł `/PATCH NOTES\|HOTFIX/i` (blog miesza z postami fabularnymi) | ✅ 200 z domu i z VPS-a (86 wpisów, 2026-11-23) | Feed ma pierwsze 300 znaków: `FullText` dla całych zmian |
| Splitgate 2 | nowa nazwa **SPLITGATE: Arena Reloaded**; https://www.splitgate.com/news to aplikacja Nuxt; jej dane to https://www.splitgate.com/news/_payload.json (200 bez id buildu, 2026-12-19) | JSON (devalue Nuxta) | — | 🔧 potrzebny dekoder devalue; **teraz się nie opłaca**: najnowszy artykuł (2026-12-15) to podsumowanie 1047 Games po zakończeniu Splitgate, poprzedni jest z kwietnia 2026 | **Steam 2918300** (JSON wydarzeń ✅) |
| AION 2 | ogłoszenia https://api-global-community.plaync.com/aion2_global/board/notice_en/article/search/moreArticle?isVote=true&moreSize=18&moreDirection=BEFORE&previousArticleId=0 · notki aktualizacji: to samo z `update_en` (własne API tablic strony JS, znalezione w jej zapytaniach; inne języki `_de`, `_fr`, `_es`, `_pt`) | JSON | tablica `update_en` (tytuły `[Notice] Patch Notes \| …`) | ✅ 200, `plaync.rs` (Beta 211a1cd; 18 i 12 wpisów 2026-12-19) | Steam 3393110 |

## Szczegóły według wydawcy

### Riot (LoL, TFT, Valorant)
- Czytaj `<script id="__NEXT_DATA__">` → `props.pageProps.page.blades[]` → pierwszy blade z `type == "articleCardGrid"` → `.items[]`.
- Pola:
  - `title`
  - `publishedAt` (ISO UTC)
  - `action.payload.url`: względny, więc dodaj adres strony z przodu. Dla `action.type == "youtube_video"` to adres YouTube.
  - `media.url`, a jeśli go nie ma, `imageMedia.url`
  - `description.body` (krótka zapowiedź)
- Język jest w ścieżce (`/en-us/`, `/pl-pl/`). Patche LoL i TFT wychodzą mniej więcej co 2 tygodnie, we wtorki o 19:00 UTC.

### Blizzard (jedno API JSON dla większości gier)
- `https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=<id>`. Używaj **jednego zapytania na grę**: przy dwóch id wróciła tylko pierwsza gra.
- Wpisy są w `feed.contentItems[].properties`:
  - `newsId` (po nim odsiewaj duplikaty)
  - `title`
  - `lastUpdated`: zmienia się przy każdej edycji, więc nigdy nie odsiewaj po nim
  - `newsUrl`
  - `staticAsset.imageUrl`: bez protokołu, więc dodaj `https:`
  - `summary`
  - `category`: **niewiarygodne**, zamiast tego użyj regexu na tytule
  - `cxpProduct.title`
- Martwe (404): `news.blizzard.com/en-us/rss`, `/en-us/feed`, `worldofwarcraft.blizzard.com/en-us/news/patch-notes`.

| Gra | cxpProductId |
|---|---|
| World of Warcraft (z Classic) | `blt2caca37e42f19839` |
| Overwatch (tylko newsy, bez patch notes) | `blt376fb94931906b6f` |
| Hearthstone | `blt5cfc6affa3ca0638` |
| Diablo IV | `blt795c314400d7ded9` |
| Diablo III | `blt2031aef34200656d` |
| StarCraft II | `bltede2389c0a8885aa` |
| Heroes of the Storm | `blt2e50e1521bb84dc6` |
| Diablo Immortal | `blt525c436e4a1b0a97` |
| Diablo II: Resurrected | `blt54fbd3787a705054` |

### Mojang (Minecraft)
- Wpisy mają `id`, `title`, `version`, `type` / `patchNoteType`, `date`, `image.url` (względny wobec `https://launchercontent.mojang.com`), `contentPath`, `shortText`.
- Pełna treść: `https://launchercontent.mojang.com/v2/<contentPath>`. Z `"FullText": true` XFeeder ją czyta (Beta bdf79f6): cała lista zmian zamiast 255 znaków.
- Wpisy nie mają adresu strony. Do linku użyj `v2/news.json`, który ma `readMoreLink`.

### HoYoverse / Kuro
- Kanały Genshina: 395 = wszystko, 396 = informacje, **397 = aktualizacje**, 398 = wydarzenia. HSR: 248 = wszystko, 249 = newsy, **250 = komunikaty**, 251 = wydarzenia. ZZZ: 288 = wszystko, 295 = newsy, **296 = komunikaty**, 297 = wydarzenia (zakładki jej strony z newsami; skąd klucz: RSSHub `lib/routes/mihoyo/zzz/news.ts`).
- Pola: `iInfoId` (id), `sTitle`, `dtStartTime` (bez strefy czasowej, prawdopodobnie UTC+8), `sContent` (pełny HTML) i `sExt`: **napis** z JSON-em, w którym `banner[0].url` to obrazek.
- Listy **nie są posortowane po dacie** (przypięte wpisy są pierwsze), więc sortuj po parsowaniu.
- Treść Wuthering Waves: `…/json/G152/en/article/<articleId>.json`; `"FullText": true` ją czyta, a tak samo artykuły AION 2 (Beta bdf79f6).
- Zapasowe źródło Genshina na HoYoLAB: `https://bbs-api-os.hoyolab.com/community/post/wapi/userPost?size=10&uid=1015537`.

### Rockstar
- `graph.rockstargames.com` odpowiada na GET z `?query=` (strona wysyła POST); introspekcja jest wyłączona, a nieznane pole zamienia całą odpowiedź w `data: null`, więc pytamy tylko o pola widziane w użyciu: `id_hash url title created primary_tags{name} secondary_tags{name}` (z RSSHub `lib/routes/rockstargames/newswire.ts`).
- `posts(page, locale, limit, tagId)`: id tagów z 200 wpisów z 2026-12-18: 666 GTA VI, 702 GTA Online, 736 Red Dead Online, 591 GTA V, 40 Red Dead Redemption, 43 Rockstar Games, 1005 CircoLoco Records.
- `created` jest w UTC (RSSHub czyta je jako czas nowojorski): wpisy mają 2:00 PM do zmiany czasu w USA 2026-11-01 i 3:00 PM po niej, a przesunięcie GTA VI z 2025-11-06 ma 9:05 PM.

### EA / Ubisoft
- EA: `__NEXT_DATA__` → `props.pageProps.initialNewsData.items[]` (`title`, `publishingDate`, `image.ar16X9`, `summary`). Sprawdzaj też osobny obiekt `featured`.
- Ubisoft: `window.__PRELOADED_STATE__` → `Updates.feed.items[]`. Data jest w formacie JS `Date.toString()`, np. „Tue Nov 03 2026 10:30:00 GMT+0000 (…)”.

### `Settings.HtmlLists` dla stron bez danych (sprawdzone 2026-12-19)

Sprawdzone przez `xfeeder preview` na żywych stronach: Lost Ark 9 wpisów, War Thunder 12, Path
of Exile `patch-notes` 30, z tytułami, linkami, datami i obrazkami. Path of Exile 2 przeszło z tego
forum na własną stronę (patrz tabela). Daty z forum Path of Exile pominięte celowo: lista nie
podaje strefy czasowej, więc XFeeder bierze czas, w którym pierwszy raz widzi wątek.

```json
{ "Settings": { "HtmlLists": {
  "https://www.playlostark.com/en-us/news": {
    "itemSelector": "div.ags-SlotModule--blog",
    "titleSelector": ".ags-SlotModule-contentContainer-heading",
    "linkSelector": "a[href*=\"/news/articles/\"]",
    "dateSelector": ".ags-SlotModule-contentContainer-date",
    "imageSelector": "img.ags-SlotModule-imageContainer-image"
  },
  "https://warthunder.com/en/game/changelog/": {
    "itemSelector": "div.showcase__item",
    "titleSelector": ".widget__title",
    "linkSelector": "a.widget__link",
    "dateSelector": ".widget-meta__item",
    "imageSelector": "img.widget__poster-media"
  },
  "https://www.pathofexile.com/forum/view-forum/": {
    "itemSelector": "td.thread",
    "titleSelector": ".thread_title .title a",
    "linkSelector": ".thread_title .title a"
  },
  "https://www.callofduty.com/patchnotes": {
    "itemSelector": ".blog-card-item, .post-grid-accordion__list li",
    "titleSelector": ".title a, .post-title",
    "linkSelector": "a[href]",
    "dateSelector": ".news-published, .pub-date",
    "imageSelector": "img.blog-image"
  }
} } }
```

Call of Duty (`/patchnotes`, sprawdzone 2026-12-19 przez własnego klienta XFeedera, który
dostaje stronę; curl i Chrome bez okna były wcześniej odrzucane): jedna karta na grę (Modern
Warfare 4, Warzone, Black Ops 7) z najnowszymi notkami i pod nią lista starszych: 38 wpisów z
tytułami, linkami i datami, karty z obrazkami. Data karty jest w `data-date` (w tekście „Last
updated: … days ago”): czytana od Beta d681d7c. Strony to żywe dokumenty (edytowane w
miejscu); XFeeder wysyła każdy URL raz.

### Inne
- **Forum Path of Exile** nie ma RSS; dopisek `/rss` zwraca ten sam HTML. Daty na liście nie mają strefy czasowej.
- **Path of Exile 2** ma od wersji 1.0 (grudzień 2026) własne forum: strona `/community/<tag>` pyta `/internal-api/community/posts?limit=20&offset=0&sort=new&tags[]=<tag>`, a wpisy to dokumenty ProseMirror. Hotfixy z 23–25 grudnia są tylko tam, nie pod `view-forum/2212`.
- **RSS Jagex** jest w ISO-8859-1. Przestrzeni nazw `dc` brakuje końcowego ukośnika, a wpisy nie są ułożone po dacie.
- **Atom FFXIV** ma dwa linki na wpis, obrazek pierwszy, więc używaj `rel="alternate"`.
- Tytuły w **RSS ESO** mają białe znaki na brzegach.
- Linki w **RSS Bungie** są względne (`/7/en/News/...`), więc dodaj z przodu `https://www.bungie.net`.
