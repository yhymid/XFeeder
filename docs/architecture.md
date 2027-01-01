# Architecture (Rust, 3.0)

**English** · [Polski](architecture.pl.md)

One binary, two modes: the **worker** (default) and the **dashboard**
(`xfeeder dashboard`). They never share memory; the dashboard edits
`config.json`/`.env`, reads the worker's telemetry snapshots, `sent.json` and the
journal, and leaves requests for the worker in `requests/`.

```
config.json + .env ──► config ──► app (scheduler) ──► feed pipeline ──► deliver
                                     │                  │  http / scrapling │  discord / telegram
                                     ▼                  ▼                   ▼
                                  telemetry          state (cache.feeds.json, cache.json)
                                     │
                                     ▼
              config.json.{network,activity}-runtime.json ◄── dashboard (axum)
                                                                   │
              app (every 30 s tick) ◄── requests/*.json ◄──────────┘  Check now, Forget
```

## Modules (`src/`)

| Module | Responsibility |
|---|---|
| `main.rs` | CLI, Tokio runtime, signal handling, worker/dashboard entry points. |
| `config.rs` | `.env` parsing, `${VAR}` resolution, 2.x and schema-v2 configs, channel collection and validation, network settings, cache-key fingerprints (current and 2.x legacy). |
| `config_check.rs` | Reading `config.json` and `.env` as people save them, advice for broken JSON, and slips that load and do nothing (typos in names, unset variables, repeated channels). |
| `app.rs` | Channel runner (pending detection, per-destination buckets, burst limit, 500 ms send pacing, persist after every confirmed send) and the round-robin scheduler (30 s tick, per-channel interval, failure backoff, optional concurrency, graceful shutdown). |
| `feed.rs` | Feed pipeline: conditional download, fallbacks, parser chain, saved-snapshot replay on failure, per-feed circuit breaker. |
| `histories.rs` | Which bucket of `cache.json` belongs to which channel, also after a hand edit that changed its key: channels renamed, moved, merged, split. |
| `moved.rs` | What a feed's last list says about the new one, before that replaces it: entries whose address changed (`Settings.MovedEntries`), old ones of a list that got longer or that a cache gave in an old version (`Settings.SkipOldEntries`). |
| `ahead.rs` | Reads a channel's feeds a few at a time (`Settings.MaxConcurrentFeeds`) and hands them over in their order; the reading goes on while the posts of one feed go out. |
| `shared.rs` | What one channel's check has just read of a feed that several channels have, for the others (`Settings.ShareFeeds`). |
| `quiet.rs` | Quiet hours (`QuietHours`): when a channel is not checked, and what comes in meanwhile as one message. |
| `held.rs` | What comes in during a channel's quiet hours (`QuietHours.Collect`) or before its next digest (`DigestAt`): kept until then. |
| `digest_at.rs` | The times at which a channel sends one message with all that came in (`DigestAt`). |
| `ping.rs`, `sender.rs`, `forum.rs`, `template.rs`, `replace.rs` | How a channel's posts go out: whom they mention (`Ping`), under which name and picture (`Username`, `AvatarUrl`), as a thread of a forum (`ForumPosts`, `ForumTags`), in the channel's own words (`Template`), without what a site writes into every one of them (`Replace`). |
| `on_time.rs` | Sources that say when something begins (Epic's next game, free weekends, Steam's sales) are looked at in that second, `Settings.OnTime`: the times of the entries that are announced, and what a list knows besides; what should have begun and has not is asked for every minute for half an hour |
| `once.rs` | An entry that two feeds of a channel have, or a giveaway that two sources list (`free_games::giveaway`), is posted once (`Settings.OncePerChannel`): which feed posted what, from memory, `__xfeeder.posted` in `cache.json` (the last 100 posts, written with every post) and `sent.json`. |
| `whole.rs` | Whether an entry has all there is to read, for `FullText`: what the parsers say about their lists (`whole`), entries that share a page. |
| `full_text.rs`, `excerpt.rs`, `about.rs`, `deal.rs`, `mail.rs` | `FullText`: the article of an entry with little text or only its beginning, what a page says about itself, the whole deal of the Pepper sites, the mail on a page of a list's archive. |
| `og_image.rs`, `image_proxy.rs` | Pictures: the one that a page names for link previews (`OgImage`), a relay for sites that do not give theirs away (`ImageProxy`). |
| `beginning.rs`, `refrain.rs`, `buttons.rs`, `byline.rs`, `contents.rs`, `addresses.rs`, `run_on.rs`, `wrapped.rs`, `breaks.rs`, `short_lines.rs`, `typed.rs`, `discussion.rs`, `steam_tables.rs`, `formula.rs` | The text of a post (`Settings.TidyPosts`): only as much of a long one as is shown, without what every post of the site has, buttons, the line with date and author, tables of contents; links repaired, lost and needless line breaks, numbers and links that stay on one line, short lines together, what authors type by hand, an aggregator's four lines as one, tables of Steam, powers and formulas. |
| `tag.rs` | The tags of a page and their attributes as a browser reads them, without a tree of the page: the feeds it names, its picture for previews, its own address, players of videos. |
| `subject.rs` | What a post is about where its title does not say it (`Settings.PostSubject`): a Steam game's name, asked for once; a repository or a package from the link, the branch of a commit from its feed's address. |
| `things.rs` | What the entries of one message with many of them are: commits, games, videos, … |
| `video.rs` | The video that plays in an entry's Discord post (`Settings.PostVideos`): from the text, the entry's elements or Bluesky, and its still. |
| `gaps.rs` | The empty line between the paragraphs of a post (`Settings.ParagraphGaps`). |
| `fold.rs` | Where a long text is parted into what stays in view and what "Read more" unfolds (`FoldText` of a channel), and that part of a Discord message. |
| `adult.rs` | Pictures that a feed marks as not for everybody (`Settings.HideAdultPictures`): read from the entry's elements; the layouts blur them or leave them out. |
| `stopper.rs` | A feed at which XFeeder itself stopped (a panic): its address goes to `cache.stopped.json`, the next start leaves it alone for some hours (`Settings.SkipCrashingFeeds`). |
| `trouble.rs` | `xfeeder://problems`: what is wrong with the worker and its feeds, as entries of a channel. The feeds' health from the state, a config that cannot be read, destinations that are gone; the list of the last check says what was told. |
| `in_flight.rs` | The post on its way (`Settings.SendJournal`): noted in `cache.sending.json` before its request, settled at the next start when XFeeder ended in between. |
| `find_feed.rs` | Where the feed of a web page may be (`Settings.FindFeeds`): feeds it names, links that look like one, the site's blog, the usual addresses; and the calendar of a page of events. Only reads the page; `feed.rs` asks for the addresses. |
| `pages.rs` | Pages whose feed follows from their own address (a package, a Steam game, a tag), and those that have it in their data. |
| `html_list.rs`, `json_list.rs` | What the config describes: a page as a list of cards (`Settings.HtmlLists`), the JSON of any API (`Settings.JsonLists`), with values in it that are watched. |
| `page_list.rs`, `price.rs` | Pages without a feed that say for search engines what they show (`ld.rs`): lists of ads, flats, goods and events, and the price of one product, watched from check to check. |
| `page_links.rs` | Pages without a feed that say nothing: the list of links that a page of news consists of, found by the tags around them, with the title, day, picture and first lines of each block, and which of them are new. |
| `registries.rs` | New versions from registries that have no feed (Flathub, AUR, Arch, npm, Firefox add-ons, App Store, Google Play, Galaxy Store, Uptodown, APKMirror, Chrome, Discord for testers, Open VSX, Modrinth, endoflife.date) and new models of a Hugging Face account, from their JSON. |
| `youtube.rs`, `telegram_channel.rs`, `bluesky.rs`, `wordpress.rs`, `rsshub.rs` | Sources with a way of their own: channels and playlists of YouTube, public Telegram channels, Bluesky, WordPress by its API, routes of an RSSHub. |
| `riot.rs`, `runeterra.rs`, `blizzard.rs`, `overwatch.rs`, `hoyoverse.rs`, `kuro.rs`, `plaync.rs`, `poe2.rs`, `osu.rs`, `epic_news.rs`, `rockstar.rs`, `ea_news.rs`, `ubisoft_news.rs` | News and patch notes of games whose makers have no feed, from the data that their own pages load. |
| `nvidia.rs`, `amd.rs`, `unity.rs`, `md_changelog.rs`, `helpcenter.rs` | Drivers, versions of Unity, changelogs that are Markdown files (OpenAI, Gemini, xAI) or one long help article (ChatGPT). |
| `free_games.rs`, `gog.rs`, `gamepass.rs` | What stores give away (Epic, Steam, GOG's catalog and front page, GamerPower), and what comes to and leaves Xbox Game Pass. |
| `workshop.rs` | Updates of a Steam Workshop item from its page of change notes. |
| `steam_calendar.rs` | The sales and fests of Steam from Valve's calendar for developers: an entry when one begins, and when a large one is announced or called off. |
| `calendar.rs`, `calendar/file.rs`, `calendar/rule.rs`, `zones.rs` | Calendars (`.ics`, [calendars.md](calendars.md)): an event is an entry when its post is due, and the worker wakes up for it (`calendar::due`). What the file says, the days of a series (`RRULE`), and time zones by name, from the system's files or a list. |
| `twitch.rs` | Who is live on Twitch, from what the page of a channel says for search engines: an entry for each broadcast. |
| `essence.rs` | Which parts of an answer decide its entries (`Settings.SkipUnchangedBody`): generation times, counters and Steam's image host are left out of the key that recognises an answer without news. |
| `http.rs` | Shared `reqwest` client(s), GET retries with `Retry-After` (none for a site in trouble), bandwidth shaping and concurrency permits, optional public-only outbound policy, byte/rate accounting. |
| `parsers.rs`, `xmltree.rs` | Feed parsers (YouTube, Atom, XML/RSS, JSON, API, regex RSS, HTML fallback) and an xml2js-compatible XML tree; blocked/challenge page detection. |
| `solver.rs` | Optional FlareSolverr-compatible `/v1` client; unwraps browser XML/JSON viewer markup. |
| `filter.rs`, `bargain.rs` | Channel `Filters` (include/exclude, regex, fields, max age), and what an entry says it costs and how much it is off (`MaxPrice`, `MinDiscount`). |
| `scrapling.rs` | Optional Python worker (`scrapling/browser_worker.py`, embedded) speaking line-delimited JSON; anti-bot signal analysis and mode selection. |
| `deliver.rs` | Discord Components V2 webhook payloads, 429 handling; Telegram HTML messages; Discord-channel source reader. |
| `state.rs` | `cache.json` (delivery history) with atomic writes, corrupt-file quarantine and an "unsafe" latch; what changes in the feeds' state and when it is saved. |
| `feed_store.rs` | `cache.feeds.json` (validators, health, saved entries): entries packed in memory, the file read and written feed by feed; the dashboard's reader of it. |
| `diagnostics.rs` | Optional always-on recorder: JSON-lines event files and a periodic Markdown latency report (`Settings.Diagnostics`). |
| `alive.rs` | Whether the worker gets on: `READY` and the watchdog of systemd, `xfeeder health`. |
| `words.rs` | XFeeder's own words in posts, English and Polish (`Settings.Language`), and the language that Steam is asked in (`Settings.SteamLanguage`). |
| `telemetry.rs` | Bounded, pseudonymised activity events and metrics for the dashboard: all of them once a minute, the news every 2 s (4 s when there is none). |
| `dashboard.rs` | JSON API, password sessions, Host/Origin checks, `If-Match` revisions, worker control. |
| `update.rs` | XFeeder updates itself: programs in `updates/` next to `config.json`, and the installed one, which lets the newest of them take over the process at every start and takes the place back from one that does not get through its first two minutes. |
| `update/news.rs` | What there is to update to: the newest release, or the newest commit of Beta whose tests have passed, and how far that is ahead (GitHub's API). |
| `update/make.rs` | `xfeeder update`, a process of its own: fetches a release or compiles the source (with a compiler that it fetches if there is none), tries the new program out, switches; how far it is stands in `updates/job.json`. |
| `unzip.rs` | Reads ZIP files as GitHub makes them: a program of a release, the source of a commit; checks their sums, writes nothing outside its folder. |
| `dashboard/simple/update_page.rs` | The page **Update**: branches, what is new, progress, what went wrong in plain words, the way back. |
| `dashboard/base_path.rs` | The dashboard below a path of another site (`XFEEDER_DASHBOARD_BASE_PATH`): taken off a request, put before the links, forms, redirects and cookies of an answer. |
| `dashboard/simple.rs` | The pages everybody sees: Start, Channels, Posts, Settings, adding a site; one question on a page, plain words in two languages, undo ([why](dashboard-design.md)). |
| `dashboard/ui.rs` | The Developer section: server-rendered HTML pages and form posts (no JavaScript; CSP `default-src 'none'`), revision-checked saves, SVG charts, journal reader, read-only Discord webhook check. |
| `dashboard/i18n.rs` | English → Polish translation of finished HTML (exact strings and patterns), chosen by the `xf_lang` cookie, else by the browser. |
| `opml.rs` | The feeds of all channels as one OPML file, and those of such a file into a channel. |
| `requests.rs` | Dashboard → worker requests: one JSON file per request in `requests/`, applied by the scheduler on each tick (`Check`, `Forget`, `Enable`, `Added`). |
| `adaptive.rs` | When a feed is checked next: right after the round times at which it publishes (`Settings.RoundTimes`); an optional interval of its own from entry dates (`Settings.AdaptivePolling`), never longer than `TimeChecker`. |
| `clearance.rs` | Temporary, optional reuse of a Cloudflare clearance cookie from the browser (`Scrapling.ReuseClearance`). |
| `github_api.rs` | GitHub REST API list endpoints as feeds; token only for api.github.com. |
| `markdown.rs` | GitHub's Markdown (issues, releases, comments of its API) as HTML, for the text path of every feed. |
| `sent.rs` | `sent.json`: message ids and entries of webhook posts, for later edits. |
| `hooks.rs` | Slack, Mattermost and any address that takes JSON as destinations. |
| `steam_merge.rs` | One post per game update: a Steam announcement and its SteamDB build edit each other's post (`Settings.SteamMerge`). |
| `mojang.rs` | Minecraft Java and Bedrock patch notes from the launcher's JSON files; each entry keeps its own id. |
| `steam_events.rs` | Steam store events JSON as a feed; patch notes told apart from news by event type. |
| `steam_changes.rs` | What changed in a Steam game, in words (`SteamPics.Details`). |
| `steam_lists.rs` | Steam's public lists: what its client shows at the start, the week's best sellers and most played games, versions of Valve's games. |
| `achievements.rs`, `steam_wishlist.rs` | New achievements of a game on Steam; the wishlist of an account: cheaper, dated, out, given away. |
| `pics_live.rs` | `SteamPics.Live`: a connection to Steam that tells of a new build within seconds. |
| `steam_new.rs` | What is new in Steam's store: games of a studio, what belongs to a game, what players look forward to; announced, dated, out. |
| `service_status.rs` | Whether a service works: status pages (Statuspage, Riot, PlayStation, Xbox, Nintendo) list what is wrong now; compared with the last list, a problem has a post when it begins and one when it is over. |
| `aurora.rs` | Magnetic storms and the aurora: NOAA's alerts, read with the other warnings. |
| `alarms.rs` | Warnings: IMGW's lists of weather and rivers in Poland, the regional warning system (RSO), MeteoAlarm for Europe; the 380 counties of Poland by name and number. |
| `steam_tokens.rs` | `xfeeder steam-tokens`: access tokens of hidden games, from the files of the Steam client. |
| `steam_free.rs` | `steampics://free`: giveaways and free weekends of all games, from Steam's packages. |
| `steam_net.rs` | A connection to Steam itself (WebSocket, anonymous): what changed since a change number, the info of apps and packages. |
| `steam_pics.rs` | `steampics://APPID`: builds, branches and change numbers from Steam itself or SteamCMD (`Settings.SteamPics`). |
| `preview.rs`, `rerender.rs` | `xfeeder preview` (what a feed gives, timings, benchmarks) and `xfeeder rerender` (rebuild sent posts). |
| `profile_tests.rs` | Snapshot tests on saved production feeds (`profiles/`). |
| `build.rs` (crate root) | Embeds the short git commit (`XFEEDER_GIT_COMMIT`) shown on the dashboard. |
| `text.rs`, `dates.rs`, `js.rs`, `ld.rs`, `diag.rs` | HTML/entity/date helpers and link normalisation, dates as feeds and pages really write them, JavaScript-compatible value semantics, what pages say for search engines (schema.org), redacting logger. |

## Delivery identity and cache

`cache.json` layout (unchanged from 2.x):

```
{ "<channelCacheKey>": { "<feedUrl>::webhook": ["<id>", …], "<feedUrl>::telegram": [...] } }
```

- Entry id = normalised `link` (tracking parameters and fragment removed),
  else `guid`, else `hash:` + 20 hex chars of SHA-1 over title/date/author/snippet.
- Lists are newest-first and capped at 2000 per bucket.
- A legacy single bucket (`"<feedUrl>": [...]`) is migrated per destination on
  first use.
- Channel cache key = `<group>:<12 hex SHA-1>` of the channel definition. 2.x
  hashed a slightly different field set; the worker computes both and uses the
  2.x key when only that one exists in the cache.
- First sight: when a destination has no history for a feed (no
  `<feed>::<target>` bucket, or an empty one, and no legacy bucket), the
  current entries are written to the bucket as already seen, except the newest
  `FirstRunSend` (by date, among entries the filter accepts). Every listed
  entry is recorded, also those the filter hides. A feed that lists nothing yet
  gets a mark with the time (`first-check:<ms>`), so its first entries are new.
- A feed whose address was corrected keeps its history (`App::keep_corrected`):
  `movedTo` in its record of `cache.feeds.json` says where a permanent redirect led,
  and `unusedSince` that it left the config within the last 24 hours. Its lists move to
  the new address, its saved entries are copied there.
- Editing a list channel, or renaming a named channel or a group, changes the
  cache key. `__xfeeder.channelKeys` in `cache.json` keeps the keys of the last
  config by place (`<group>#<position>`), `formerKeys` those that went out of use
  in the last 24 hours, `channelIs` what each of them was (a hash of its
  destinations and one of its feeds). A channel with the same two hashes under
  another key is the same channel and gets the whole bucket, whatever its new key
  held before (`histories.rs`). Any other channel without a history takes over what
  the keys of the last config hold for its feeds: the bucket moves to the channel in
  the old place or with most of the feeds, others get their feeds' lists; of a feed
  that two channels had, the list of the one that posted to the same place. Its
  messages in `sent.json` follow. A check of the former channel that is still
  running ends first; when two channels exchange their keys, all checks do, and
  none starts until the new config is in use.
- A page's history is kept under the feed it leads to. When it leads to another
  address, the list moves there with the feed (`App::follow_feed`), unless less than
  half of the new feed's entries are in it: then it is another feed of the site.
- `Filters` decide only what is pending: history decisions see every listed
  entry. Entries hidden by a filter on a later check are not recorded, so
  relaxing a filter can let them through.
- When a destination is permanently unreachable (deleted thread/webhook,
  revoked token, unknown chat) the rest of that channel run skips it; the next
  interval tries again with a single request.
- Only ids of **confirmed** sends are written, and the file is saved after
  each one, so a crash never loses delivery history or causes duplicates.

## Scheduling

- Due channels (their `TimeChecker` interval has elapsed) are started one
  after another in round-robin order; the scheduler sleeps 30 s only when no
  channel is due. 2.x considered one channel per 30 s tick, so a due channel
  could wait up to N × 30 s.
- After a run with errors the next run is delayed by `interval × 2^(n-1)`,
  capped at 8 intervals or 1 hour.
- With `Settings.AdaptivePolling` a channel wakes up for its earliest due feed
  and fetches only the feeds that are due.
- On each tick the worker applies waiting dashboard requests: *Check now*
  makes a channel due at once, *Forget* removes one id from a bucket (deferred
  while that channel is running) and saves `cache.json`.
- `MaxConcurrentChannels > 1` runs different channels in parallel. A channel that takes longer than
  10 s is not counted (`Settings.OvertakeSlow`), up to three of them. Within a channel
  `MaxConcurrentFeeds` feeds are read at once (`ahead.rs`), one per site, and posted in the order
  of the config. Those that wait for the turn of their site (32 at most) take no place.
- A feed of several channels is asked once (`shared.rs`, `Settings.ShareFeeds`): a channel takes the
  saved entries, as after a 304, when another one read the feed up to two minutes ago.
- On SIGTERM/SIGINT no new channel starts; running ones get
  `network.shutdownGraceMs` to finish, then are cancelled. A second signal
  cancels immediately.
- State is flushed before exit.

## Changes compared with 2.x

- Workshop plugins and the Docker image are not ported.
- The HTTP client retries `406`/`415` responses once with `Accept: */*`;
  some sites (e.g. gry-wideo.pl) reject the feed-specific Accept header.
- Healthy XML/JSON responses are not scanned for anti-bot body signatures,
  which avoids false positives on articles that mention "captcha" etc.
- Response bodies are decoded with `encoding_rs` (BOM, valid UTF-8, header
  charset, document declaration); 2.x mapped ISO-8859-2/windows-1250 bytes
  one-to-one, garbling Polish characters.
- The Scrapling `get` mode is handled by the persistent Python worker instead
  of spawning the Scrapling CLI.

## How "never posts twice" works

Every entry gets an identity, the first of these that exists:

1. a key the source gives it (Steam builds, Minecraft patch notes);
2. its link, cleaned of `utm_*` and other tracking parameters and of `#…`, so
   `https://site.com/post?utm_source=rss` and `https://site.com/post` are the same entry;
3. its guid;
4. a hash of title, date, author and text, for entries with neither.

The identities already sent are kept per channel and per destination (Discord, Telegram) in
`cache.json`, up to 2000 per feed (entries the feed still lists are never dropped), and the file is rewritten right after each successful
send (written to a temporary file and renamed, so a crash never leaves it half written).
Only one worker can use a `cache.json` at a time.

Examples:

- **A new feed** with 50 old entries: the first check marks them all as seen and posts none,
  or only the newest `FirstRunSend` of them. The channel is not flooded.
- **An edited post** (new title or text, same link): not posted again.
- **A feed that lists two entries under one link** (kernel.org, release notes pages): each
  keeps its own identity (`link#guid`) from then on, so neither is posted again when the
  other one disappears.
- **A restart or a crash**: history is on disk, so after the restart only really new
  entries are sent. When stopping, no new post starts, and one on its way has
  `shutdownGraceMs` to be answered.
- **A post without an answer** (Discord took too long, the connection broke off): it may be
  there or not, so it counts as sent, with an error in the log. `Settings.RetryUnconfirmed`
  posts it again instead.

Limits:

- A site that changes the links of its old entries (a new address scheme, a new domain)
  makes them new entries, unless their guids stay the same (onet, 24.11: 21 entries).
- History belongs to the feed URL: changing a feed's address starts a new history, and only
  the first-check rule (`FirstRunSend`) keeps the old entries from being posted.
- If the worker is killed in the moment between Discord accepting a post and the history
  being saved, that one post can come again.

## How sites behind Cloudflare are fetched

1. Every feed is first fetched with a plain request (a fraction of a second).
2. Only when the site answers 403/429/503 or with a challenge page ("Just a moment…"),
   XFeeder opens a real browser through [Scrapling](../scrapling/README.md) (Chromium with
   Patchright), which passes Cloudflare's check like a visitor would, or asks
   FlareSolverr. Feeds that never block never start a browser.
3. With `Scrapling.ReuseClearance`, the cookie the browser got is reused for plain
   requests until it expires.

Example from production: boop.pl takes about 26 s per check through the browser and 8–11 ms
when the cookie is reused; gry-wideo.pl stopped blocking, and with `"fallback": true` went
from 10.5 s back to 0.3 s on its own.

Limits:

- Scrapling must be installed next to XFeeder (or the `scrapling` Docker image used): about
  1.6 GB with Chromium, and a few hundred MB of memory while a browser runs.
- It passes Cloudflare's automatic check. A page that wants a person to solve a CAPTCHA,
  a firewall rule against your server's IP (403 without `cf-mitigated`), or other services
  (DataDome, Akamai) may still block.
- It is meant for public feeds that a browser can open; it does not log in or get around
  paywalls. Mind the site's terms.

## 3.1 engineering research

[3.1 architecture and reliability research](RESEARCH_3_1_ARCHITECTURE.md) looked at how 3.1 reads feeds,
schedules and delivers, at its rules for addresses and for the browser, at the dashboard and at how to
measure. Its two findings, too early requests after Discord's 429 and gaps in the list of addresses that
are not public, are fixed in 3.2; what became of the rest stands in the [roadmap](roadmap.md).
