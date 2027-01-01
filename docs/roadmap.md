# Roadmap: ideas from comparable projects and 3.1 engineering priorities (2026-12)

**English** · [Polski](roadmap.pl.md)

Forty-four related projects (two rounds, and MonitoRSS in December) were reviewed for features
worth bringing into XFeeder. This page records what was taken, what is a candidate and what was
rejected, so the review does not have to be repeated.

## Implemented in 3.0

| Feature | Source of the idea | Notes |
|---|---|---|
| `Solver` (FlareSolverr `/v1` API) | FlareSolverr, Byparr, TRAWL, byparr-proxy, fu_cloudflare | Opt-in per feed or `Auto`. |
| Feed autodiscovery from web pages | Easy-to-RSS, morss | History kept under the discovered URL. |
| Telegram photo with caption, text fallback | RSS-to-Telegram-Bot, rss-to-telegram-worker | `SendPhoto: false` to disable. |
| First-check baseline (`FirstRunSend`) | rss-to-telegram-worker ("first fetch establishes a baseline"), FeedCord (only posts newer than start), rss-discord-bot (`lastPubDate`) | Without it a new feed, a new destination or an edited channel (new cache key) replayed the whole feed. |
| Channel `Filters` (include/exclude, regex, fields, case, max age) | FeedCord `PostFilters` (substring + `label:`), RSSHub `filter`/`filterout`/`filter_case_sensitive`/`filter_time` | Category matching covers FeedCord's `label:`. |
| Charset detection (header, `<?xml encoding>`, `<meta charset>`) | feedparser `encodings.py` | Fixed garbled ISO-8859-2/windows-1250 text. |
| Scrapling 0.5 compatibility, `solve_cloudflare` forwarded | Scrapling `docs/migrating-to-v0.5.md` | 0.5 removed `DynamicSession`; CDP moved to `RemoteSession`. |
| Reuse of a Cloudflare clearance cookie (`Scrapling.ReuseClearance`) | XFeeder measurement (plain HTTP with the browser's cookie and User-Agent) | Temporary, off by default; `false` restores the browser path. |
| Per-feed adaptive interval (`Settings.AdaptivePolling`) | XFeeder diagnostics (delay was almost all `TimeChecker` wait) | Never slower than `TimeChecker`. |
| Editing sent posts (`sent.json`, `xfeeder rerender`) | – | Rebuilds Discord posts in the current layout. |
| Steam + SteamDB in one post (`Settings.SteamMerge`) | – | The second source edits the first post. |
| GitHub REST API as a source (`Auth.GitHubToken`) | – | 5000 requests/h, private repos, read-only. |
| `xfeeder preview` and feed profiles | – | What a feed gives, timings, snapshot tests. |
| Dashboard: logs, charts, channel page, webhook check, delivery history with *Forget*, *Check now*, feeds with problems | – | See [dashboard guide](dashboard.md). Covers part of the failing-feeds candidate below, without disabling feeds. |

## Implemented in 3.2

| Feature | Source of the idea | Notes |
|---|---|---|
| Long Telegram posts (`Telegram.LongPosts`) | RSS-to-Telegram-Bot, flowerss-bot | The Discord post text as Telegram HTML, split into messages of at most 4096; off by default. |
| Telegram albums for several pictures (`Telegram.MediaGroups`) | RSS-to-Telegram-Bot | The pictures of the Discord gallery as one `sendMediaGroup`; off by default. |
| Full text for entries with little text (channel `FullText`) | morss, rss-proxy | Off by default; public addresses only, the first 1 MB, remembered an hour. Images: `OgImage`. |
| WordPress REST API as a source (`/wp-json/wp/v2/posts`) | TheLovinator1/discord-rss-bot | Featured image, author, categories, article text; the link stays the identity. |
| Posts in forum and media channels (`Settings.ForumPosts`, channel `ForumTags`) | – | Each entry opens a post of its own, named after its title; a webhook could only write into a thread that was there. Checked against Discord's documentation and a local stand-in, not on a real forum. |
| Per-channel message templates (channel `Template`, Discord and Telegram) | TheLovinator1/discord-rss-bot | The post text with `{title}`, `{text}`, `{link}`, `{author}`, `{site}`, `{subject}`, `{date}`, `{categories}`, `{offer}`; the image and buttons stay. Whole custom layouts (other components) are not done. |
| Alerts and lists over other channels' feeds (`xfeeder://channels`, `xfeeder://channel/News`) | – | A channel names others in place of their feeds. With `Filters` it posts what names a word in any feed, with `DigestAt` it lists the day. Nobody is asked twice (`ShareFeeds`). |
| Filters by price and discount (`MaxPrice`, `MinDiscount`), for offers that are over (`SkipExpired`), for several fields at once, for single feeds (`Filters.Feeds`) | MonitoRSS (expressions over several fields) | Prices are read from the offer, the first line of a deal or the title. |
| Corrections of what posts show (channel `Replace`) | MonitoRSS (steps of its custom placeholders) | A text or a regular expression goes, or gets other words, in titles, texts or both. Filters and the history see what the site wrote. `preview --channel` names what the rules found. |
| YouTube: channel, tab and playlist pages as feeds; the `Shorts` category | TheLovinator1/discord-rss-bot | `/videos` reads videos without Shorts (`UULF…`), `/shorts` and `/streams` their own feeds; an `@name` page is fetched once. |
| A site's address instead of its feed's: the feed is found and remembered (`Settings.FindFeeds`) | Easy-to-RSS, morss | On by default. Links on the page, the site's blog, the usual addresses; 237 of 252 front pages lead to a feed (175 by `<link rel="alternate">` alone). |
| OPML export and import on the Channels page (`/channels/opml`, `/channels/import-opml`) | rss-to-telegram-worker, FreshRSS | Import adds a pasted file's feeds to one channel, skips what it has, keeps its history key. |
| Quiet hours (channel `QuietHours`) | MultiNotify | Not checked automatically in the window; the next check sends what came in. Local time or `UtcOffset`. With `Digest` that check sends Discord and Telegram one list message instead (off by default). With `Collect` the feeds are checked in the window, so that short ones lose nothing (off by default). |
| Bluesky as a source (`public.api.bsky.app` `getAuthorFeed`, `getFeed`, `getListFeed`) | DiscordNewsBot, Tausendsassa | No sign-in. Reposts, quotes, link cards and images; accounts labelled `!no-unauthenticated` are skipped. |
| Public Telegram channels as a source (`https://t.me/<name>`) | RSSHub, RSS-Bridge | From the page Telegram shows to a browser; no account, no bot. |
| Slack, Mattermost and JSON webhooks (channel `Slack`, `Mattermost`, `JsonWebhook`) | MultiNotify | Each with its own history, so adding one sends nothing old. Feed text cannot ping anyone (zero-width space after `@`, Slack escaping). With a `Body` of your own the JSON webhook also reaches ntfy, Gotify, Microsoft Teams and Google Chat. |
| `rsshub://route` with your instance (`Settings.RssHub`) | RSSHub, RSSWorker | No default instance; the feed keeps its `rsshub://` address. |
| Image relay for hotlink-protected images (`Settings.ImageProxy`) | rsstt-img-relay | Off by default; a prefix with or without `{url}`, optional hosts, per channel too. |
| `og:image` for entries without an image (channel `OgImage`) | FeedCord `ImageParserService` | Off by default; public addresses only, the first 256 KB of the page, remembered 6 h. |
| Disable a feed after N failures in a row (`Settings.DisableAfterFailures`) | rss-to-telegram-worker (10 failures), FeedCord `EnableAutoRemove` | Off by default. The dashboard shows the state and has **Fetch again**; nothing is removed from `config.json`. |
| Skip parsing when the body is unchanged (`Settings.SkipUnchangedBody`) | ifnmg-news-bot (`content_hash`) | On by default, `false` = always parse. The body key is saved with the feed snapshot, so a restart of the same build reuses it. 106 local feeds without `ETag`/`Last-Modified`, 5 checks: 510 -> 102 parses, CPU 3.43 -> 1.92 s. |

### Not from this page

What came to 3.2 without having been on the list. Each change is described in the
[changelog](../CHANGELOG.md); "on" can be turned off with `false`, a source works once its address is
in `RSS`.

| Area | What was added | Default |
|---|---|---|
| Games without a feed | Giveaways of Epic, Steam, GOG and GamerPower; Riot, Blizzard, HoYoverse, Wuthering Waves, AION 2, Path of Exile 2, osu!, Fortnite, Rocket League, Fall Guys, Rockstar, EA, Ubisoft; Xbox Game Pass; outages and maintenance of Epic, Discord, Riot, PlayStation, Xbox, Nintendo and every Statuspage | sources |
| Everyday life | Warnings of weather, rivers and other dangers for a county, a voivodeship or a country of Europe (IMGW, RSO, MeteoAlarm) | sources |
| Programs without a feed | NVIDIA and AMD drivers, Unity, the changelogs of the OpenAI, Gemini and xAI APIs, ChatGPT's release notes; new versions from Flathub, the AUR, Arch, npm, the App Store, Google Play, the Galaxy Store, Modrinth and other registries; betas and alphas of Discord and Chrome for Android; Steam Workshop | sources |
| Any page, any API | Lists of cards (`Settings.HtmlLists`), the JSON of any API (`Settings.JsonLists`), prices, ads, flats and events that a page tells search engines, the links of a page of news without a feed (`Settings.PageLists`, [pages.md](pages.md)), sitemaps; the page of a category, a tag, a forum, a package, a game or a GitLab project leads to its feed (`Settings.FindFeeds`) | `HtmlLists`, `JsonLists` off, `PageLists`, `FindFeeds` on |
| Steam | Builds without SteamCMD (`SteamPics.Direct`), within seconds (`Live`), of hidden games (`Tokens`), with their changes in words (`Details`) | off |
| | Every giveaway and free weekend (`steampics://free`), discounts of chosen games (`#sales`), wishlists, new games of a studio, achievements, best sellers, most played games, the deals of the front page, what changed in builds of CS2, Dota 2 and Deadlock | sources |
| Posts | A name and a picture for each channel (`Username`, `AvatarUrl`), posts in Polish (`Settings.Language`), silent posts (`Silent`), many entries as one message (`DigestFrom`), all of a day or a week as one (`DigestAt`) | off |
| | Videos that play in the post (`PostVideos`), a button for podcasts, the game or repository a post is about (`PostSubject`), larger pictures and no broken ones (`DropBrokenImages`) | on |
| Texts | Without menus, buttons, tables of contents, captions and repeated titles; lists, tables, code and headings as on the page (`TidyPosts`) | on |
| | `FullText` also takes the articles of feeds that give excerpts, with their videos | with `FullText` |
| No post twice, none lost | An entry of two feeds (`OncePerChannel`), new addresses (`MovedEntries`), a feed that gets longer or comes in an old version (`SkipOldEntries`), a crash while sending (`SendJournal`), a rearranged config | on |
| | A feed that suddenly lists other links (`RepostGuard`) | off |
| A worker that goes on | One bad feed (`SkipCrashingFeeds`), a full disk, damaged state, a clock set back, a long pause Discord asks for; a feed that is back is noticed sooner (`QuickRecovery`); a watchdog for systemd, `xfeeder health` | on |
| | What is wrong with it, as posts: feeds that do not answer, a webhook that is gone, a broken `config.json` (`xfeeder://problems`) | source |
| Network | Headers by address (`RequestHeaders`), content through the proxy (`Proxy.Content`), another address of the Bot API (`Telegram.ApiUrl`) | off |
| | Sites that refuse a browser's name are asked as XFeeder (`HonestUserAgent`) | on |
| Tools | A channel can be paused, `--check-config` finds slips, `xfeeder preview` names the switches that help a feed (`--pages`) and says what a channel's filters leave out (`--channel`), feeds broken at random as a test, [notes on Rust](rust-notes/README.md) | – |
| Less work | 668 feeds and pages checked every minute for seven minutes, a tenth with news: 288 -> 61 MB of memory, 51 -> 15 s of CPU; 100 feeds: 9.3 -> 1.9 MB written a minute; the texts of feeds: half the work | on |

## After 3.2, on Beta

| Feature | Source of the idea | Notes |
|---|---|---|
| Updates from the dashboard: **Main** (releases) or **Beta** (the newest tested commit, compiled on the server) | the user | `Settings.UpdateBranch`, the page **Update**, `xfeeder update`. Nothing happens without the button. The new program is tried before, runs as the same process, and goes back by itself if it ends three times in its first two minutes. |
| Rules for pings (`Ping` as a list: roles, words, prices for each) and the question "Who to ping" on a channel's page | the user, MonitoRSS | One message mentions by each rule once. |
| A limit of login tries for each browser that has logged in before | [source audit](#beta-source-audit-2026-12-31) | Strangers who guess do not keep the owner out. |
| A tighter fence for the systemd services (`hardening.conf.example`) | source audit | Optional. |
| A short list of Python packages for Scrapling, with checksums | source audit | 23 instead of 75. |

## Candidates

| Feature | Source | Why / cost |
|---|---|---|
| Telegraph pages for long posts on Telegram | RSS-to-Telegram-Bot, flowerss-bot | Long posts (`Telegram.LongPosts`) and albums (`Telegram.MediaGroups`) are done. Needs a Telegraph account and its token. Medium. |
| TLS-impersonating HTTP client | curl-impersonate-rs, warpsock, cuimp | Only if `Solver`/Scrapling are not enough; adds native dependencies. |
| Mastodon/Misskey timelines | cf-fedi-timeline-rss-worker | Public Mastodon accounts already have `/@user.rss`; only home timelines need the API. Low priority. |
| Parts of an article's page in a template (`{price}` by a CSS selector) | MonitoRSS | A request for every entry. `FullText`, `HtmlLists` and the sources with a price of their own cover most of it. Medium. |
| A new post when a field of an entry changes | MonitoRSS (comparisons) | Against "no entry twice", so only for chosen feeds. Price steps, new builds and the end of a giveaway have sources of their own. |

### Second review (26 more projects)

Implemented from it: FlareSolverr-compatible `Solver` (FlareSolverr, Byparr,
TRAWL; using the returned page instead of replaying cookies follows
byparr-proxy, per-feed opt-in follows the fu_cloudflare TT-RSS plugin), feed
autodiscovery (Easy-to-RSS, morss) and Telegram photos (RSS-to-Telegram-Bot).

Not useful for XFeeder: legitbot (server-side bot verification), quality-
playbook (AI review method, not a feature), Major-project-list (exercise
list), vinted-bot (marketplace scraper; its silent first pass matches
`FirstRunSend`), Cloudflare proxy workers (framer-proxy-worker,
cloudflare-rss-feed-proxy, rss-proxy-aggregator: hosting-side), bimp
(closed runtime), simoniz0r/discord-rss-bot (shell script).

## Not planned

| Project | Reason |
|---|---|
| Reddit as a source (discord-feed-bot) | Not possible any more: Reddit ended its RSS feeds on 13 November 2026 and closes public API access by March 2027 (registered apps only, [TechCrunch, 30.9.2026](https://techcrunch.com/2026/09/30/reddit-is-killing-rss-feeds-ending-public-api-access-because-of-ai-bots/)). |
| RSS-Bridge, RSSHub (self-hosting), RSSWorker | Feed *generators*; run them next to XFeeder and add their URLs as feeds. |
| FreshRSS | Full reader. WebSub needs a public callback endpoint, which a worker behind NAT does not have. |
| jpmonette/feed | Go library for *generating* feeds. |
| Jackett | Torrent indexer proxy (Torznab), unrelated. |
| plenaryapp/awesome-rss-feeds | Feed list, useful only together with OPML import. |
| Cloudflare Workers ports (cf-fedi-timeline, rss-cloudflare, rss-discord-bot, ifnmg-news-bot) | Different runtime (D1/KV/Queues/cron); their per-chat rate limiting is covered by the 500 ms send pacing and 429 handling. |
| Discord slash commands for managing feeds (ifnmg-news-bot, rss-discord-bot) | XFeeder posts through webhooks and is managed via `config.json`/dashboard; a bot application would be a new component. |


## 3.1 engineering audit (2026-12-31)

The [3.1 architecture, reliability and security research](RESEARCH_3_1_ARCHITECTURE.md) looked at `main`
at version 3.1.0. What became of its priorities:

1. Discord's 429 is waited out as long as the answer says: fixed in 3.2 (`50ebd1e`).
2. Public addresses are told by the ranges of IANA's registries: fixed in 3.2 (`23c1f2d`).
3. A post that nobody confirmed: 3.2 writes each post down before it is sent (`SendJournal`), and
   `RetryUnconfirmed` says whether it goes out again. No worker can promise "exactly once" over HTTP.
4. Telegram's `retry_after` is waited for up to 60 seconds inside a send, and a longer one is put off to a
   later check.
5. The browser worker answers at most 64 MB (3.2, `a2d4811`). A long test of its memory is open.
6. Measurements stand in the changelog with each change. Test loads that others can run are open.

## Beta source audit (2026-12-31)

[Beta source audit](BETA_SOURCE_AUDIT_2026-12.md) is a review of the code by reading alone. Each of its
findings was looked up in the code afterwards, and tried where that was possible. What came of them, by
their numbers:

**Fixed in 3.2**

| Finding | What it was | Commit |
|---|---|---|
| DELIVERY-001, SENT-001 | A damaged `cache.sending.json` or `sent.json` was taken for an empty one | `2042c35` |
| DELIVERY-002, DISCORD-001 | A closed channel (429, `shared`) was asked again after a second or two | `50ebd1e` |
| DELIVERY-004 | A stop while a post was being noted counted it as sent | `2e5fe56` |
| DELIVERY-006 | `SteamMerge` could post an update twice when Discord did not answer | `7a7bf7b` |
| SSRF-001, NET-002 | Three IPv6 ranges for tests and documentation passed for public | `23c1f2d` |
| SCRAPLING-001 | What the browser worker answers had no limit (64 MB now) | `a2d4811` |
| PARSE-001, PARSE-002, XML-001 | 15 MB of tiny entries became 3.6 GB in memory (39 MB now) | `aebf711` |
| FEED-001 | A host that only ends like youtube.com was read as YouTube | `a84f716` |
| SCHEDULER-001 | All sites below `.co.uk` or `.com.pl` were taken for one | `5286bdb` |
| STEAMPICS-001 | A damaged `steam_pics.json` was taken for a first start | `5a51dbc` |
| STEAMPICS-002 | A state of Steam that could not be saved was not tried again at the end | `8a4cb0e` |
| DASHBOARD-001, -002, -003 | Names of webhooks, two forms at once, "connected" without an answer | `b79c04e` |
| DASH-001 | 2 MB were read from somebody who had not logged in (16 KB now) | `fb4c118` |
| REQUEST-003 | A press of a button was lost when its file could not be read at once | `a577b98` |
| OPML-001 | A very long OPML list was compared with itself | `936be30` |
| DIAG-002 | `session`, `sid`, `jwt`, `code` stood in the log | `333f2b7` |
| RELEASE-001 | A release could have another number than the program | `cf76308` |
| SCRAPLING-002, DOCS-001 | The documentation said something else than the code | in the audit itself |

**Fixed after 3.2**

- FEEDSTORE-001, -002: two channels that asked for the same feed at the same moment could get two states of
  it, and the older one could be saved last. The second one waits for the answer to the first now.
- DASHBOARD-004: ten passwords a minute were for everybody together, so a stranger who guessed kept the
  owner of a public dashboard out. A browser that has logged in before has ten of its own now.
- STEAMPICS-003, -004, DIAG-001: Steam's state kept the games that nobody follows any more (a month now),
  its log could pass 20 MB by one write, and a day's diagnostics had room for any number of warnings (5,000
  kinds now; 766 came up with 668 feeds).
- SUPPLY-001: the Python packages of the browser worker have checksums now, and there are 23 instead of 75.
- DEPLOY-001: `deploy/systemd/hardening.conf.example` fences both services in. It is optional, and was tried
  with a real systemd: start, feeds, posts, the dashboard and its journal, a hang, a stop.
- SSRF-002, NET-003: with `Proxy.Content`, which is off unless you set it, the proxy looks up the name of a
  page again. That cannot be helped from here; the configuration guide says which proxy to give it.

**Wrong**

These were tried on 1 January 2027: with a program that is made to crash on one feed, with tests, and with
26,342 entries of 1,024 feeds and pages that the test run had saved.

- SCHED-001, RUNONCE-001: a crash on one feed is said to leave the worker half alive, and `--once` to report
  success. The audit missed `panic = "abort"` in `Cargo.toml`: the whole program ends, `--once` with the
  exit code 134, and after the next start `SkipCrashingFeeds` leaves that feed out while the others are read.
- MOVED-002: an entry is said to be taken for an old one that moved when its title *or* its date is the same,
  and the beginning of its text. It has to be the same title *and* time, once in each list, and the old one
  has to be gone. Of 54 entries that were taken for moved, all had moved.
- ONCE-002: that entries with different guids should be different ones. Of 1,290 pairs of one article in two
  feeds, 386 have two guids: each of them would be posted twice.
- The half of FEED-001 about JSON: a text that says `"votes_up":1` is not taken for a count, since JSON puts
  a backslash before the quotation marks. And `5f00::/16` of NET-002 was refused before, too.
- STATE-002: the audit took it back itself.

**True on paper**

- IDENTITY-001: links that differ only behind the `#` (`/#/article/a`) are one entry when the feed shows a
  single one at a time and has no guid. None of the 1,024 feeds is like that. A change of what an entry is
  would need a way to carry over all histories.
- DELIVERY-005, -007: the disk refuses a write, and the program dies before the next one. DELIVERY-008:
  one write takes longer than all the time that the worker has for stopping (5 s).
- REQUEST-001, -002: a hundred presses of "Forget" that all wait for one busy channel.
- MOVED-001, ONCE-001, -003: an entry counts as known when several things agree, its address or its title
  and its date or its text. Two with one address whose titles differ only behind the 160th character are one
  story. Neither was among the 26,342 entries.
- BUILD-001: the base images of the Docker images are not fixed, so that each build takes the security
  updates of that day. Which ones a published image was built from stands in its provenance.
- STOP-001: without its list of crashed feeds the worker tries them all again, which is the safe side.
- STEAMNET-001 to -004: they need Steam's own servers to send broken answers, over TLS.
- STEAM-001, -002: the password of SteamCMD stands in `.env` with the same rights as in its script.
- DASHBOARD-005: the undo of a new webhook leaves its address in `.env`, where nothing uses it.
- MARKUP-001: no way was found to turn it into harm, by the audit either.
- RESOURCE-001: 44 GB are 176 answers of 256 MiB at once, with every setting at its largest. As it comes
  there are at most 16 of 16 MiB; 668 feeds and pages took 61 MB.
