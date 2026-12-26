# Feed quirks seen in real sources

[← Index](../README.md) · [Polski](feed-quirks.pl.md)

These are odd things found while checking real feeds, first on 2026-11-23 and again in December 2026. Each one can break a feed reader, so they are collected here in one place. Code fixes belong in XFeeder's own branches; this file only records how the sources behave.

## Formats

| Quirk | Seen in | What to do |
|---|---|---|
| Atom served as `Content-Type: text/html` | Unreal Engine RSS | detect the format from the body, not the header |
| RSS 1.0 / RDF (`<rdf:RDF>` root, items outside `<channel>`) | Slashdot, Debian News | look for `item` under `rdf:RDF` |
| Dates in `dc:date` instead of `pubDate` | RDF feeds | read `dc:date` |
| Non-standard time zone `Z` in an RFC 822 date | s&box RSS | accept `Z` as UTC |
| Date without a time zone | HoYoverse (`2026-11-04 07:00:00`), PoE forum | assume the publisher's zone (HoYo: UTC+8) |
| JS `Date.toString()` dates | Ubisoft (`Tue Nov 03 2026 10:30:00 GMT+0000 (…)`) | custom parse |
| ISO-8859-1 encoding | Jagex RSS | honour the XML encoding declaration |
| `dc` namespace without its trailing slash | Jagex RSS | match the namespace loosely |
| Titles wrapped in HTML (`&lt;p&gt;Title&lt;/p&gt;`) | Unreal Engine | strip tags from titles |
| Titles padded with spaces / newlines | ESO RSS, Steam RSS (`" Minor Update"`) | trim |
| Two `<link>`s, image first | FFXIV Lodestone Atom | use `rel="alternate"` |
| Relative links | Bungie (`/7/en/News/...`), Riot, Mojang images | resolve against the site |
| Protocol-relative image URLs (`//host/...`) | Blizzard, Microsoft | prefix `https:` |
| A JSON field that is itself a JSON string | Steam `jsondata`, HoYoverse `sExt` | parse twice; Steam `jsondata` is sometimes `[]`, not an object (59 of 1978 posts) |
| BBCode tags with attributes | Steam bodies: `[p align="start"]` (7072× in 1978 posts), `[url="…" style="…"]`, `[url= https://…]` (space after `=`), `[img src="…" style="…"]`, `[td colwidth="…"]`, `[color=#…]`, `[dynamiclink href="…"][/dynamiclink]` | match tags with optional attributes |
| Every body starts with `<?xml encoding="utf-8"?>` | blender.org RSS (`content:encoded`) | drop processing instructions before HTML → text |
| Hashed app-art paths | Steam `header.jpg` for newer apps | check the image; fall back to `library_hero.jpg`, then none |
| Lists not sorted by date (pinned items first) | HoYoverse, Kuro, Jagex | sort by date after parsing |
| One page = many entries, no per-entry link | ChatGPT / Claude apps release notes | use the date heading as the id |
| "Living" articles that get edited instead of new posts | Diablo IV patch notes, Call of Duty patchnotes | watch the edit time / a content hash |
| SteamCMD account login (steampics:// with Login) | SteamCMD on the VPS | checked 2026-11-27: Deadlock (1422450) gives depots and the public build only with an account that has it (21 depots, build 26966428); anonymous gives only `common`. With a Steam Guard mobile authenticator SteamCMD prints "Please confirm the login in the Steam Mobile app" and waits only ~68 s, then `ERROR (Timeout)`; three unattended password logins timed out. One interactive `steamcmd +login NAME +quit` in a real terminal (approved in the app) saved the session (`ConnectCache` in `~/.local/share/Steam/config/config.vdf`); later `+@NoPromptForPassword 1 +login NAME` works without prompts. |
| Guild Wars 2: no source has every update | forum RSS (Invision, Cloudflare), Steam 1284210, guildwars2.com/en/feed/, api.guildwars2.com/v2/build | checked 2026-11-26: the release-notes forum RSS has one topic per scheduled release and none of the hotfixes (11-11, 11-12, 11-16, 11-17, 11-24 exist only on the wiki); Steam 1284210's last 12 events are blog news (event_type 28), no patch notes; guildwars2.com/en/feed/ is WordPress news teasers; /v2/build only gives the build number (limit 300 burst, 5/s). The wiki's Special:Ask Atom feed (games/publishers.md) covers releases and hotfixes. |
| Line breaks are content in Steam post bodies | Steam events JSON `announcement_body.body` (BBCode) | Steam shows `\n` as a line break; many patch notes are one item per line with no `[list]` (Hades II `· …`, Marvel Rivals `- …`). Treated as HTML they collapse into one line. XFeeder keeps them since Beta e66c15e. |
| JSON entries with no link of their own | Mojang `javaPatchNotes.json` (424 entries) and `bedrockPatchNotes.json` (82) | identity must come from the entry's `id`, not the feed URL; the image is an object (`{title, url}`, path relative to the host); Bedrock dates are plain days and `shortText` starts with the title glued to the first sentence; minecraft.net article URLs cannot be derived from the title (6 of 9 guesses 404, 2026-11-26). XFeeder reads both since Beta 07c99af. |
| Several items share the same `<link>` | kernel.org `kdist.xml` | fall back to `guid` for identity |
| Enclosure that is audio, not an image | podcast feeds (NPR), Substack's articles read aloud (6 of 526 feeds) | check `enclosure@type` before using it as an image; the length is in `itunes:duration`, as seconds (`3120`) or as `52:00` and `1:02:10`. XFeeder has a button "Listen (52 min)" since Beta a4d8b43 |
| JSON Feed with the text and the pictures only in `content_html`, files in `attachments` | 16 JSON feeds: 368 of 397 entries have a text there, 108 a picture, 18 an `image` | read them as the HTML of an RSS entry; XFeeder since Beta fe87838 |
| Titles cut at 70 characters with `…` | commit feeds of GitHub (14 of 60 commits) | the text begins with the whole title; XFeeder since Beta c2a4e89 |
| Only the beginning of each article, ending in `…` or `[…]` | 38 of 526 feeds, 23 of them always: WordPress with "Excerpt" (55 words), and Hytale, Techno Tim, Quanta Magazine, seclists.org | read the article: XFeeder with `FullText` since Beta 65b79e1. What the feed gives tells where the article begins on its page |
| Mails as a row of `<pre>` between `<!--X-Body-of-Message-->` and its end, broken at 70 to 120 characters, with a PGP signature and the footer of the list | archives made by MHonArc: seclists.org (oss-sec, fulldisclosure, nmap-dev and more) | they are text, not code: join the lines of each paragraph; XFeeder since Beta 781d00c |
| Category as an object (`domain` / `term` attribute) | GitHub Changelog, Atom feeds | filter on the category text |
| Noise entries in a releases feed | OpenClaw `releases.atom` (`release-publish/...`) | Include filter on the title |
| All links temporarily point at a CI preview host | Mesa news RSS on 2026-11-25: for a while 494 entries linked `mesa.pages.freedesktop.org/-/mesa3d.org/-/jobs/<job>/artifacts/…` instead of `www.mesa3d.org`, so link-based identity saw old releases as new and reposted them; the links are back to normal | identify by host-independent slug, or refuse old entries (by date) when a whole known feed turns new at once |
| Same entries under new links, guid unchanged | Onet Wiadomości on 2026-11-24: 21 entries got a new link format (`/1795482011830/4/...`) with the same guid and were posted again | identify by guid when it is unique; XFeeder 3.1 records a `guid:<g>` alias |
| Zero dates instead of none | Star Citizen status RSS (`0001-01-01`, seen 2026-12) | treat 0001, 1900, 1970-01-01 and 9999 as "no date" |
| The body differs at every request though nothing is new | Steam (time of the request, the pictures' host in turns), YouTube (view counts), pages with a one-time token | compare the entries, not the bytes; XFeeder does (`Settings.SkipUnchangedBody`) |
| Links wrapped in a "you are leaving" page | every link out of Steam's store RSS: `steamcommunity.com/linkfilter/?u=https%3A%2F%2F…`; links to places in the page become `http://#name` there | unwrap it, drop the ones without a host; XFeeder since Beta 9dd0a9d |
| HTML escaped twice, so a post shows `<figure><img src=…` | Cursor changelog RSS | leave such a line out |
| BBCode left in the HTML (`[h5]`, `[color=#33FFDD]`, `[expand …]`, now and then a whole post), a backslash written twice | Steam's store RSS: 77 of 2,035 posts of 205 games (2026-12-23) | read the tags that have an end; XFeeder since Beta 781c534. The events JSON has them all, as BBCode |
| HTML in the author's name (`Adam Harvey &#38; Walter Pearce`) | WordPress `dc:creator` (Rust Foundation) | decode it |
| A caption that reads as a sentence of the text | `<figcaption>` in 57 of 529 feeds (2,230 of them on 2026-12-23) | leave it out where its picture is not shown |
| The feed's name for its section inside the titles (`[aktualnosci] …`) | ITHardware `/rss.xml` | take `/feed` |
| Two addresses for one site, both in the links | Nauka w Polsce (naukawpolsce.pl, scienceinpoland.pl) | identity by `guid` |
| Every entry dated with the moment of the request | Security Bez Tabu | identity by link; such a feed always looks new |
| The feed has the game's number, not its name (`<title>251570 RSS Feed</title>`) | every feed of Steam's store, the events JSON too | ask `store.steampowered.com/api/appdetails?appids=N&filters=basic` once per game (3 KB); XFeeder since Beta a85b9d0 |
| Titles that are only a version (`0.17.8`) | PyPI's feed of a project, releases on forges | add the name from the link; XFeeder since Beta 715c7c9 |
| Lists in brackets inside HTML, often without an end (`[LIST][*]One[*]Two`) | Slickdeals | read them as lists; XFeeder since Beta bc46b80 |
| Links of release notes go through a page of the store's own (`…outgoing…/v1/<hash>/https%3A//…`) | addons.mozilla.org API | the rest of the path is the address |
| A date that is a joke or a mistake (Prism Launcher 12.0.0: 2011-11-11) | Flathub's release notes, written by the authors | do not sort or filter such sources by age |
| A changelog in Markdown that changes its shape without a word: headings one level deeper, cards with the same news before it, ids as `{#…}` instead of `{% id="…" %}` | OpenAI's and Gemini's API docs, both between 2026-12-18 and 22 | read headings by what they say, not by their level; XFeeder since Beta ca16c3d, and since 1c509fd its log says when all entries of a feed lost their dates, links or texts |
| Text that repeats the title as its first sentence ("Mesa 26.3.3 is released. This is a bug fix release.") | Mesa, OpenAI's news, single posts elsewhere (535 of 13,307 on 2026-12-24) | leave the sentence out; XFeeder since Beta 59060a0 |
| Shortcodes of the forum software in the text (`[shortcode id="5877328"/]`) | Pepper, hotukdeals, dealabs, mydealz (10 of 1,050 deals of a day) | leave them out; XFeeder since Beta 6d78625 |
| The `ETag` of one language gives `304 Not Modified` for another | Steam's store RSS and events when `l=` or `lang_list=` changes | ask without it once; XFeeder since Beta ae478a5 |
| The day of a post written in the language of the list | Fortnite (`17 gru 2026`, `17. Dez. 2026`), Rockstar (`10.12.2026, 15:00`, `26. 12. 10. 오후 3:00`; only English has the month first) | read it by language; XFeeder since Beta 80f50a3 and f9f8d4a |
| Lists typed with signs, as plain lines | `·`, `・`, `●`, `‣`, `*`, `+`, `–`: 58 entries of 26 feeds (Hades II, Palworld, Hunt: Showdown, Valheim, Stardew Valley, Valve's notes in Polish) | two lines with the same sign are a list, three with a dash; XFeeder since Beta 276a99b |
| Names of files that chats turn into links (`README.md`, `install.sh`, `lsposed.zip`) | release notes everywhere: `.md`, `.sh` and `.zip` are ends of addresses, and anybody can own the site | write them so that no link comes of it; XFeeder since Beta 7855999 |
| The excerpt, cut off with `…`, above the paragraph it was made from | NVIDIA's blog for developers, all 100 entries | leave it out; XFeeder since Beta de6f3d5 |
| Titles escaped twice (`&lt;progress>`) | Servo's blog | decode once more for showing only; XFeeder since Beta d682b2d |
| An office as the author (`hey`, `packages`, `support`) | packages at PyPI: the name of a mail address | no author; XFeeder since Beta bb3ebf6 |
| A sitemap has addresses and no titles | `x.ai/sitemap.xml` (`/news/grok-4-7`) | the page's `og:title`; XFeeder since Beta 78b07c1 |
| The post's own title in the last sentence ("The article … appeared first on …") behind other words of its paragraph | thisiscolossal.com, 9 of 10 entries | leave the sentence out; XFeeder since Beta b7cf2b3 |
| A feed that is hours behind its site: it comes from a cache of the site's own | gsmmaniak.pl: 95, 98, 104, 162, 358 and 360 minutes on 2026-12-25 (median of 1,694 posts of all sources that day: 5 minutes) | read the links of the front page: `https://www.gsmmaniak.pl/#links` (51 at once; since Beta 6dab8d1, before that `#links` took the feed of a page that names one) |
| An old version of the whole feed, for hours | thisiscolossal.com: the entries of February 2026 from 12:57 on 2026-12-25 on, after new ones on the 23rd. esahubble.org's picture of the week and totylkoteoria.pl have two versions in turn: 44 of 95 answers in three days ended in December 2025, and 50 of 96 in September 2026. Some server or cache behind the address is not up to date | known entries are not new, and neither is an entry older than all the feed had; XFeeder since Beta 664afb2 (`Settings.SkipOldEntries`), and 7c7a54b does not call such a feed a silent one |
| Local times without a zone | GamerPower: New York | read them so; XFeeder since Beta fcbe778 |

## Blocking and errors

| Behaviour | Where | What to do |
|---|---|---|
| HTTP 200 with an HTML error page | `steamcommunity.com/games/<numeric id>/rss` for vanity apps | check that the body is a feed |
| HTTP 200 with `Success:"0"` | NVIDIA driver API, nothing found | treat as "no data" |
| HTTP 200 with a bot-challenge page | Black Desert (Incapsula), gitlab.freedesktop.org (Anubis) | treat as blocked, use the fallback |
| Browser UA blocked, bot UA allowed | intel.com (home IP), Codeberg, fortnite.com, osu.ppy.sh (from a datacenter IP, 2026-12-19); on 2026-12-23 also Bleeping Computer, Schneier on Security, OMG! Ubuntu, SpaceNews, Rest of World, the blogs on WordPress.com, Daniel Lemire (HTTP 520), Programista, Konsolowe.info: 11 of 290 sites against one (amd.com) that takes only the browser's | XFeeder's Beta asks again under its own name after 403, 405, 406, 418 or 520 (`Settings.HonestUserAgent`); 3.1 needs `RequestHeaders` for the site |
| Bot UA stalls, browser UA allowed | amd.com (home IP) | per-host UA; datacenter IPs may behave differently, so test from the server |
| Datacenter IP blocked (403) | lowcygier.pl, boop.pl (anti-bot challenge) from the XFeeder VPS; both 200 from home | browser fallback on the server |
| Images blocked from a datacenter IP | blender.org `wp-content/uploads` images (403 from the VPS) | post without the image, or fetch it from home |
| Datacenter IP blocked with any UA | intel.com, en-forum.guildwars2.com (403 "Request not allowed from this Internet Service Provider") from the XFeeder VPS | browser fallback or another source (GW2: Steam 1284210) |
| Page missing its data block 1 time in 4 | amd.com | a missing block means "no data", never "removed" |
| 410 Gone after an API retirement | Artificial Analysis v2 data API | drop the source |
| Scraping forbidden by the site | steamdb.info (FAQ + 403 to non-browser clients; robots.txt `Disallow: /api/PatchnotesRSS/`) | take the data from Steam itself (anonymous SteamCMD `app_info_print`) |
| Feeds that ended | Reddit (13 November 2026; `.rss` now leads to a login), the wikis on Fandom | remove the source |
| 404 or 500 for channels that exist | YouTube's channel feeds, for hours at night | never treat a 404 there as "gone"; ask again later |
| A script to solve before the page (JDM Shield) with HTTP 200 | crazynauka.pl | treat as blocked |
| Feeds that send cloud networks something else | Chris's Wiki (one old entry) | check from the machine that will read it |
| Feed advertised in `<head>` but returns HTML | Star Citizen comm-link RSS | check the body |
| A section's feed leads to the whole site's | GitHub's blog since it moved to blog.github.com (December 2026): `/changelog/label/copilot/feed/`, `/engineering/feed/` | read the whole feed and filter on `categories` |
| 308 / 301 / 307 redirect | WordPress `/rss` → `/feed/` (gry-wideo.pl, lowcygier.pl), Mesa news RSS (drops `www.`), Gemini blog RSS, Fall Guys and Rocket League news (`?lang=`) | follow it and store the new address |
| The page of a section names the whole site's feed first, its own after it | WordPress (`/feed/`, `/comments/feed/`, `/category/x/feed/`), Discourse (`/posts.rss`, `/latest.rss`, `/c/x/6.rss`): 18 of 60 section pages on 2026-12-23 | take the one whose address is the page's; on a single WordPress post that one is its comments. XFeeder since Beta b4b637d |
| The page refuses programs, the feed does not | Kickstarter, Royal Road, Stack Overflow, Letterboxd (403), crates.io (404) | go straight to the feed's address; XFeeder since Beta 1284a08 |
| The feed named on every page is the whole site's | PyPI (`/rss/updates.xml` on each project), Flathub (new apps) | `/rss/project/NAME/releases.xml`; Flathub's `/api/v2/appstream/ID` |
| 429 after a few requests | steamcommunity.com (groups, Workshop) | longer intervals; the store's host is not affected |

## Polling politeness

| Source | Cache / limit | Sensible interval |
|---|---|---|
| Steam events JSON | `max-age=300`, `If-Modified-Since` → 304 | 10–15 min per game |
| Steam store RSS | `max-age=120` | 10–15 min |
| Steam Web API | 100,000 calls/day (Steam API terms) | — |
| Epic free games | CDN cached | 30 min |
| Game Pass lists | — | 6 h |
| NVIDIA / AMD / Intel | Akamai caches (AMD `max-age=900`) | 30–60 min |
| SteamDB PatchnotesRSS | `ttl` 3600, "heavily cached" | ≥ 60 min, or replace with SteamCMD/PICS |
| SteamCMD `app_info_print` (PICS) | one login per run; 8 apps in 8 s | 10–15 min, all apps in one run |
| Steam itself (PICS, `steampics://`) | one connection for all apps; the list of changes goes back 3–4 hours for games, half a day for packages (2026-12-23) | live (`"SteamPics": { "Live": true }`), or every 10 min |
| GitHub `releases.atom` | 10 entries only | 15–30 min for busy repos |
