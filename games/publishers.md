# Games: publisher sources (not Steam, or better than Steam)

[← Index](../README.md) · [Polski](publishers.pl.md)

Checked **2026-11-23** with plain public GET requests, no login. "Official" means the publisher hosts the data. Unless it is a real RSS/Atom feed, it is still an **undocumented website backend** that can change shape, so read every field defensively.

Format legend:
- **RSS / Atom**: XFeeder reads it today; at most a `Filters` entry is needed.
- **JSON**: a plain JSON endpoint; needs an adapter.
- **NEXT**: JSON inside `<script id="__NEXT_DATA__">` in the HTML; needs an adapter.
- **HTML**: a list in server-rendered HTML; needs CSS selectors.
- **Steam**: see [steam.md](steam.md).

## Summary

| Game | Best official source | Format | Patch filter | Status | Fallback |
|---|---|---|---|---|---|
| League of Legends | https://www.leagueoflegends.com/en-us/news/tags/patch-notes/ | NEXT | page is already patch-notes only | ✅ 200 | — (no RSS: `/rss.xml` 404) |
| Teamfight Tactics | https://teamfighttactics.leagueoflegends.com/en-us/news/tags/patch-notes/ | NEXT | drop `action.type = youtube_video` | ✅ 200 | `/en-us/news/game-updates/` |
| Valorant | https://playvalorant.com/en-us/news/tags/patch-notes/ | NEXT | tag page | ✅ 200 | — |
| Legends of Runeterra | https://playruneterra.com/api/articles?locale=en-us&offset=0&limit=10 (the API the JS news page loads) | JSON | tag `Patch Notes` (category) | ✅ 200 (2026-12-19), `runeterra.rs` (Beta 169c1b2) | — |
| World of Warcraft (+ Classic) | https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=blt2caca37e42f19839 | JSON | title `/hotfix\|patch notes/i`; Classic = title contains `Classic` | ✅ 200 | — |
| Overwatch 2 | https://overwatch.blizzard.com/en-us/news/patch-notes/ | HTML | every `h3.PatchNotes-patchTitle`; anchor `id="patch-YYYY-MM-DD"` | ✅ 200 | Steam 2357570 |
| Hearthstone | https://hearthstone.blizzard.com/en-us/api/blog/articleList/?page=1&pageSize=12 | JSON (full HTML body; date = `publish` epoch ms, `created_at` is the draft time 7–39 days earlier; article link = `defaultUrl`; image = `thumbnail.url`) | `tags` contains `patch` or title `/patch notes/i` | ✅ 200 | Blizzard API `blt5cfc6affa3ca0638` |
| Diablo IV | https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=blt795c314400d7ded9 | JSON | title `/patch notes/i` (also PTR) | ✅ 200 | Steam 2344520 |
| Diablo III | …`feedCxpProductIds%5B%5D=blt2031aef34200656d` | JSON | **must** check `cxpProduct.title == "Diablo III"` (feed mixes in D4) | ✅ 200 | — |
| Diablo II: Resurrected | …`feedCxpProductIds%5B%5D=blt54fbd3787a705054` | JSON | title `/patch notes/i` | ID found, feed not tested | — |
| Diablo Immortal | …`feedCxpProductIds%5B%5D=blt525c436e4a1b0a97` | JSON | title `/patch notes/i` | ID found, feed not tested | — |
| StarCraft II | …`feedCxpProductIds%5B%5D=bltede2389c0a8885aa` | JSON | title `/patch notes/i` | ✅ 200 | — |
| Heroes of the Storm | …`feedCxpProductIds%5B%5D=blt2e50e1521bb84dc6` | JSON | title `/patch notes/i` | ✅ 200 | — |
| Minecraft Java | https://launchercontent.mojang.com/v2/javaPatchNotes.json | JSON | `type` = `release` / `snapshot` | ✅ 200 | `v2/news.json` |
| Minecraft Bedrock | https://launchercontent.mojang.com/v2/bedrockPatchNotes.json | JSON | all entries; `patchNoteType` (sometimes missing) | ✅ 200 | `v2/news.json` (`newsType` contains `Bedrock`) |
| Genshin Impact | https://sg-public-api-static.hoyoverse.com/content_v2_user/app/a1b1f9d3315447cc/getContentList?iAppId=32&iChanId=397&iPageSize=10&iPage=1&sLangKey=en-us | JSON | channel 397 = Updates; title `/Update Details\|Maintenance/` | ✅ 200 | HoYoLAB official account (below) |
| Honkai: Star Rail | https://sg-public-api-static.hoyoverse.com/content_v2_user/app/113fe6d3b4514cdd/getContentList?iPage=1&iPageSize=10&sLangKey=en-us&isPreview=0&iChanId=250 | JSON | channel 250 = notices; title `/Update Details/` | ✅ 200 | `iChanId=248` = all news |
| Zenless Zone Zero | https://sg-public-api-static.hoyoverse.com/content_v2_user/app/3e9196a4b9274bd7/getContentList?iPageSize=5&iPage=1&sLangKey=en-us&iChanId=296 | JSON | channel 296 = Notices; title `/Update Announcement/` | ✅ 200 (2026-12-18, 468 posts) | Steam 4162040 |
| Wuthering Waves | https://hw-media-cdn-mingchao.kurogame.com/akiwebsite/website2.0/json/G152/en/ArticleMenu.json | JSON (whole archive, unsorted) | title `/Patch Notes/` | ✅ 200 | Steam 3513350 |
| GTA V / GTA Online | https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22en_us%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D (Newswire's GraphQL API, GET; `tagId` 702 GTA Online, 591 GTA V, 666 GTA VI) | JSON | none needed (one tag per URL) | ✅ 200 (2026-12-18) | Steam 271590 (mirrors Newswire, sometimes a day later), Enhanced 3240220 |
| Red Dead Redemption 2 | the same API with `tagId%3A736` (Red Dead Online) or `tagId%3A40` (Red Dead Redemption) | JSON | none needed | ✅ 200 (2026-12-18) | Steam 1174180 |
| Apex Legends | https://www.ea.com/games/apex-legends/apex-legends/news?type=game-updates | NEXT | title `/patch notes\|latest update/i` | ✅ 200, `ea_news.rs` (Beta c852a18; 14 entries on 2026-12-19) | **Steam 1172470 is better** ("Latest Update" posts) |
| EA SPORTS FC | https://www.ea.com/games/ea-sports-fc/fc-27/news (**slug changes every year**) | NEXT | title `/Title Update\|Pitch Notes/i` | ✅ 200, `ea_news.rs` (Beta c852a18; 14 entries on 2026-12-19) | Steam 4080220 (FC 27) |
| Call of Duty / Warzone | https://www.callofduty.com/patchnotes | HTML | links `/patchnotes/YYYY/MM/<slug>` | ✅ 200, `Settings.HtmlLists` (selectors below; 38 entries on 2026-12-19) | — (pages are living documents) |
| Rainbow Six Siege | https://www.ubisoft.com/en-us/game/rainbow-six/siege/news-updates | HTML + `window.__PRELOADED_STATE__` | title `/patch notes/i` | ✅ 200, `ubisoft_news.rs` (Beta 9e9a072; 7 entries on 2026-12-19; also any `…/news-updates` page, e.g. The Division 2) | Steam 359550 |
| Fortnite | https://www.fortnite.com/news.data?lang=en-US (data twin of the news page; tag pages `/news/tag/<tag>.data`) | JSON (React Router turbo-stream) | title heuristics or a tag page; Epic rarely posts patch notes now | ✅ 200 in the cloud browser (2026-12-18; the HTML page gave 403 to a Chrome UA from home on 2026-11-23, not rechecked) | status RSS https://status.epicgames.com/history.rss (incidents only) |
| Rocket League | https://www.rocketleague.com/news.data?lang=en (data twin of the news page) | JSON (React Router turbo-stream) | title `/Patch Notes/` (articles carry no tags) | ✅ 200 (2026-12-18) in a browser; **403 to XFeeder's own client (2026-12-19): needs Scrapling** | — |
| Fall Guys | https://www.fallguys.com/news?lang=en-US | NEXT (no `.data` twin: 404 on 2026-12-18) | title `/update/i` | ✅ 200, `epic_news.rs` (Beta 25d560f; 20 entries on 2026-12-19) | — (low cadence) |
| Destiny 2 | https://www.bungie.net/en/rss/News | **RSS** | title `^Destiny 2 (Update\|Hotfix)` (feed mixes in Marathon) | ✅ 200 | Steam 1085660 |
| Marathon | https://www.bungie.net/en/rss/News | **RSS** | title contains `Marathon` | ✅ 200 | Steam 3065800 |
| Path of Exile | https://www.pathofexile.com/forum/view-forum/patch-notes | HTML | whole forum = patch notes | ✅ 200 | Steam 238960; https://www.pathofexile.com/news/rss (announcements) |
| Path of Exile 2 | https://pathofexile2.com/community/patch-notes | JSON (the list behind the page) | the tag of the page: `patch-notes`; news: https://pathofexile2.com/community/announcement | ✅ 200, `poe2.rs` (Beta 4757674; 20 entries each with the whole text on 2026-12-25) | Steam 2694490 |
| RuneScape | https://secure.runescape.com/m=news/latest_news.rss | **RSS** | `category = Game Updates` | ✅ 200 | — |
| Old School RuneScape | https://secure.runescape.com/m=news/latest_news.rss?oldschool=true | **RSS** | `category = Game Updates` | ✅ 200 | — |
| osu! | https://osu.ppy.sh/home/changelog?stream=lazer (send `Accept: application/json`; in 3.1 and from a datacenter IP also an honest User-Agent, which Beta sends by itself since 8185b48 (checked 2026-12-23: 21 entries with no setting): `"Settings": { "RequestHeaders": { "https://osu.ppy.sh/": { "User-Agent": "XFeeder (+https://github.com/yhymid/XFeeder)", "Accept": "application/json" } } }`) | JSON | `stream` = lazer / stable40 / web | ✅ 200 (2026-12-19 from a cloud machine: XFeeder's default browser UA got 403 from Cloudflare even with the Accept header, its own UA 200: 21 builds; the news Atom 20 entries) | news Atom https://osu.ppy.sh/home/news?format=atom; API v2 = 403 Cloudflare |
| Roblox | https://devforum.roblox.com/c/updates/release-notes/62.rss | **RSS** | title `^Release Notes for \d+` | ✅ 200 | `/c/updates/announcements/36.rss` |
| Star Citizen | https://status.robertsspaceindustries.com/index.xml (status page RSS; no patch-notes feed: the comm-link RSS returns HTML) | RSS | `"Filters": { "Include": ["/Live Deployment/"] }` (a deployment = a patch going live) | ✅ 200 (2026-12-19, `xfeeder preview`: 268 entries, parser `parseXML`) | — |
| Elder Scrolls Online | https://www.elderscrollsonline.com/en-us/rss/news | **RSS** | title `/Patch Notes/` | ✅ 200 | Steam 306130 (the forum feed is behind Cloudflare) |
| Guild Wars 2 | https://en-forum.guildwars2.com/forum/6-game-release-notes.xml/ | **RSS** | whole forum = update notes | ✅ 200 from home; ❌ **403 from the XFeeder VPS** ("Request not allowed from this Internet Service Provider", any UA, 2026-11-23) | on a server: **Steam 1284210**; https://api.guildwars2.com/v2/build (build id change = patch, 200 from the VPS) |
| Guild Wars 2 (wiki, all updates) | https://wiki.guildwars2.com/index.php?title=Special:Ask&q=%5B%5BHas+context%3A%3AGame+update%5D%5D&sort=Has+release+date&order=desc&limit=10&p%5Bformat%5D=feed&p%5Btype%5D=atom&p%5Bpage%5D=full | **Atom** | one entry per `Game updates/YYYY-MM-DD` page, releases **and hotfixes**, full text | ✅ 200 from home (2026-11-26); not yet tested from the VPS. Official wiki hosted by ArenaNet, no Cloudflare. Pages written by volunteers, <1 h to ~1.5 days after the update; `updated` changes on every edit (dedupe by id); text has `<style>` blocks and a Previous/Next box. robots.txt disallows Special:Ask for crawlers: poll gently (30–60 min). | the forum RSS above |
| Black Desert | official site behind an Incapsula block page | — | — | ❌ | **Steam 582660** |
| Lost Ark | https://www.playlostark.com/en-us/news | HTML | slug ends in `-release-notes` | ✅ 200 | **Steam 1599340 is better** |
| World of Tanks | https://worldoftanks.eu/en/rss/news/ | **RSS** | `category = Updates` | ✅ 200 | `.com` / `.asia` hosts |
| World of Warships | https://worldofwarships.eu/en/rss/news/ | **RSS** | `category = Game Updates` (+ `Work in Progress` = dev blog) | ✅ 200 | — |
| Final Fantasy XIV | https://na.finalfantasyxiv.com/lodestone/news/news.xml | **Atom** | `category = Updates` (+ Maintenance) | ✅ 200 | `topics.xml` (big "Patch X.Y Notes") |
| War Thunder | https://warthunder.com/en/game/changelog/ | HTML | whole page = changelog | ✅ 200 | Steam 236390 |
| Escape from Tarkov | site is a JS app, no feed (rechecked 2026-11-23: `/news` has no links in the HTML, `/rss` 404; 2026-12-19 from a cloud machine every page answers 403 "Your IP has been temporarily blocked", so its requests could not be watched) | — | — | ❌ | **Steam 3932890** |
| Hytale | https://hytale.com/rss.xml | **RSS** | title `/PATCH NOTES\|HOTFIX/i` (the blog mixes in story posts) | ✅ 200 home and VPS (86 items, 2026-11-23) | The feed has the first 300 characters: `FullText` for the notes |
| Splitgate 2 | renamed **SPLITGATE: Arena Reloaded**; https://www.splitgate.com/news is a Nuxt app; its data is https://www.splitgate.com/news/_payload.json (200 without the build id, 2026-12-19) | JSON (Nuxt devalue) | — | 🔧 needs a devalue decoder; **not worth it now**: the newest article (2026-12-15) is 1047 Games' postmortem on Splitgate, the one before is from April 2026 | **Steam 2918300** (events JSON ✅) |
| AION 2 | announcements https://api-global-community.plaync.com/aion2_global/board/notice_en/article/search/moreArticle?isVote=true&moreSize=18&moreDirection=BEFORE&previousArticleId=0 · patch notes: the same with `update_en` (the JS site's own board API, found by watching its requests; other languages `_de`, `_fr`, `_es`, `_pt`) | JSON | the `update_en` board (titles `[Notice] Patch Notes \| …`) | ✅ 200, `plaync.rs` (Beta 211a1cd; 18 and 12 entries on 2026-12-19) | Steam 3393110 |

## Details per publisher

### Riot (LoL, TFT, Valorant)
- Read `<script id="__NEXT_DATA__">` → `props.pageProps.page.blades[]` → the first blade with `type == "articleCardGrid"` → `.items[]`.
- Fields:
  - `title`
  - `publishedAt` (ISO UTC)
  - `action.payload.url`: relative, so prefix the site origin. For `action.type == "youtube_video"` it is a YouTube URL.
  - `media.url`, else `imageMedia.url`
  - `description.body` (short teaser)
- Locale is in the path (`/en-us/`, `/pl-pl/`). LoL and TFT patches come out about every 2 weeks, on Tuesdays at 19:00 UTC.

### Blizzard (one JSON API for most games)
- `https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=<id>`. Use **one request per game**: two ids returned only the first game.
- Items are in `feed.contentItems[].properties`:
  - `newsId` (dedupe on this)
  - `title`
  - `lastUpdated`: moves on every edit, so never dedupe on it
  - `newsUrl`
  - `staticAsset.imageUrl`: protocol-relative, so prefix `https:`
  - `summary`
  - `category`: **unreliable**, use a title regex instead
  - `cxpProduct.title`
- Dead (404): `news.blizzard.com/en-us/rss`, `/en-us/feed`, `worldofwarcraft.blizzard.com/en-us/news/patch-notes`.

| Game | cxpProductId |
|---|---|
| World of Warcraft (incl. Classic) | `blt2caca37e42f19839` |
| Overwatch (news only, no patch notes) | `blt376fb94931906b6f` |
| Hearthstone | `blt5cfc6affa3ca0638` |
| Diablo IV | `blt795c314400d7ded9` |
| Diablo III | `blt2031aef34200656d` |
| StarCraft II | `bltede2389c0a8885aa` |
| Heroes of the Storm | `blt2e50e1521bb84dc6` |
| Diablo Immortal | `blt525c436e4a1b0a97` |
| Diablo II: Resurrected | `blt54fbd3787a705054` |

### Mojang (Minecraft)
- Entries have `id`, `title`, `version`, `type` / `patchNoteType`, `date`, `image.url` (relative to `https://launchercontent.mojang.com`), `contentPath`, `shortText`.
- Full body: `https://launchercontent.mojang.com/v2/<contentPath>`. With `"FullText": true` XFeeder reads it (Beta bdf79f6): the whole list of changes instead of 255 characters.
- Entries have no web URL. For a link, use `v2/news.json`, which has `readMoreLink`.

### HoYoverse / Kuro
- Genshin channels: 395 = all, 396 = info, **397 = updates**, 398 = events. HSR: 248 = all, 249 = news, **250 = notices**, 251 = events. ZZZ: 288 = all, 295 = news, **296 = notices**, 297 = events (the tabs of its news page; source of the key: RSSHub `lib/routes/mihoyo/zzz/news.ts`).
- Fields: `iInfoId` (id), `sTitle`, `dtStartTime` (no time zone, probably UTC+8), `sContent` (full HTML), and `sExt`: a JSON **string** whose `banner[0].url` is the image.
- The lists are **not sorted by date** (pinned items come first), so sort after parsing.
- Wuthering Waves body: `…/json/G152/en/article/<articleId>.json`; `"FullText": true` reads it, and the same way the articles of AION 2 (Beta bdf79f6).
- HoYoLAB fallback for Genshin: `https://bbs-api-os.hoyolab.com/community/post/wapi/userPost?size=10&uid=1015537`.

### Rockstar
- `graph.rockstargames.com` answers GET with `?query=` (the site POSTs it); introspection is off and an unknown field turns the whole answer into `data: null`, so only fields seen in use are asked: `id_hash url title created primary_tags{name} secondary_tags{name}` (from RSSHub `lib/routes/rockstargames/newswire.ts`).
- `posts(page, locale, limit, tagId)`: tag ids from 200 posts on 2026-12-18: 666 GTA VI, 702 GTA Online, 736 Red Dead Online, 591 GTA V, 40 Red Dead Redemption, 43 Rockstar Games, 1005 CircoLoco Records.
- `created` is UTC (RSSHub reads it as New York time): posts read 2:00 PM until the US clocks went back on 2026-11-01 and 3:00 PM after, and the GTA VI delay of 2025-11-06 reads 9:05 PM.

### EA / Ubisoft
- EA: `__NEXT_DATA__` → `props.pageProps.initialNewsData.items[]` (`title`, `publishingDate`, `image.ar16X9`, `summary`). Also check the separate `featured` object.
- Ubisoft: `window.__PRELOADED_STATE__` → `Updates.feed.items[]`. The date is in JS `Date.toString()` format, e.g. "Tue Nov 03 2026 10:30:00 GMT+0000 (…)".

### `Settings.HtmlLists` for pages without data (checked 2026-12-19)

Checked with `xfeeder preview` on the live pages: Lost Ark 9 entries, War Thunder 12, Path of
Exile `patch-notes` 30, with titles, links, dates and images. Path of Exile 2 left that forum
for its own site (see the table). The dates of the Path of Exile forum are left out on
purpose: the list writes no time zone, so XFeeder uses the time it first sees a thread.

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

Call of Duty (`/patchnotes`, checked 2026-12-19 through XFeeder's own client, which gets the
page; curl and headless Chrome were turned away earlier): one card per game (Modern Warfare 4,
Warzone, Black Ops 7) with the newest patch notes, and a list of the older ones under it: 38
entries with titles, links and dates, the cards with images. A card's date is in `data-date`
("Last updated: … days ago" in the text): read since Beta d681d7c. The pages are living
documents (edited in place); XFeeder posts each URL once.

### Others
- **Path of Exile's forum** has no RSS; a `/rss` suffix returns the same HTML. The dates in the list have no time zone.
- **Path of Exile 2** has a forum of its own since version 1.0 (December 2026): the page `/community/<tag>` asks `/internal-api/community/posts?limit=20&offset=0&sort=new&tags[]=<tag>`, whose posts are ProseMirror documents. The hotfixes of 23–25 December are only there, not at `view-forum/2212`.
- **Jagex RSS** is ISO-8859-1. The `dc` namespace lacks its trailing slash, and items are not date-ordered.
- **FFXIV Atom** has two links per entry, the image first, so use `rel="alternate"`.
- **ESO RSS** titles are padded with whitespace.
- **Bungie RSS** links are relative (`/7/en/News/...`), so prefix `https://www.bungie.net`.
