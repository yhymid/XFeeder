# XFeeder configuration (`config.json`)

**English** · [Polski](configuration.pl.md)

This document has two parts:

- **Part 1: a guide in three levels.** Start at the easy level and go further only when
  you need something.
  - [Level 1: Easy](#level-1-easy-a-first-working-config): one feed to one Discord
    channel, 5 minutes.
  - [Level 2: Medium](#level-2-medium-several-channels-threads-filters-telegram): several
    channels, forum threads, filters, Telegram, diagnostics.
  - [Level 3: Hard](#level-3-hard-sites-that-block-bots-cloudflare): sites that block bots
    (Cloudflare and other protections).
- **Part 2: [every setting](#part-2-every-setting)**: what each key does, defaults and
  requirements.

A complete example file: [`config.json.example`](../config.json.example).

**How it works in short:**
- XFeeder checks **channels** every so often. A channel is a list of feeds (RSS, Atom,
  JSON Feed, YouTube, a plain page that links its feed) and where new entries go: a
  Discord webhook, Telegram or both.
- Every entry is sent to every destination **exactly once**. The history of sent entries
  is kept in `cache.json`.
- **Changes to `config.json` and `.env` are picked up on their own**, on the next round
  (about every 30 s). A restart is needed only for `Settings.Diagnostics` and after
  installing Scrapling.
- Key names are case-sensitive: `TimeChecker` works, `timechecker` does not.

---

# Part 1: guide

## Level 1: Easy (a first working config)

**Goal:** new entries from one feed reach one Discord channel.

**Step 1. Webhook.** In Discord: channel settings → *Integrations* → *Webhooks* →
*New Webhook* → *Copy Webhook URL*.

**Step 2. The `.env` file** (in the same folder as `config.json`):

```dotenv
DISCORD_WEBHOOK=https://discord.com/api/webhooks/123456/abcdef
```

**Step 3. The `config.json` file:**

```json
{
  "channels": {
    "news": {
      "Webhook": "${DISCORD_WEBHOOK}",
      "RSS": ["https://wiadomosci.onet.pl/.feed"],
      "FirstRunSend": 1
    }
  }
}
```

**Step 4. Check and start:**

```sh
./xfeeder --check-config      # must show "warnings": []
./xfeeder --dry-run --once    # fetches the feeds, posts nothing: shows whether the feed works
./xfeeder                     # the real run
```

### What each line means

| Line | Meaning |
|------|---------|
| `"channels": { … }` | A channel group. The name must start with `channels`. |
| `"news": { … }` | A channel named `news`. The name shows in the logs and the history of sent entries is kept under it, so the channel can be edited freely later. |
| `"Webhook": "${DISCORD_WEBHOOK}"` | Where to post. `${…}` takes the value from `.env`, so the webhook URL does not sit in the config. |
| `"RSS": [ … ]` | The list of feeds. There can be many. |
| `"FirstRunSend": 1` | On the first check, send the 1 newest entry so you can see right away that it works. Without it, the first check only remembers the existing entries and only new ones are sent. |

### What happens by default (no need to write it)

| Setting | Default | When to change it |
|---------|---------|-------------------|
| `TimeChecker` (how often to check, in minutes) | 30 | You want it faster: an entry waits half an interval on average, so with 30 min that is about 15 min of delay. |
| `RequestSend` (how many entries at once from one feed) | 5 | The feed publishes many at once and you want them all: raise it. |
| `FirstRunSend` | 0 | See above. |
| `DigestAt` (one message a day, a week) | a post for each entry | Too many posts: `"DigestAt": "18:00"` sends one list with everything new at six in the evening. |

**Most common problems at this level:**
- `missing delivery target`: the `${…}` variable does not exist in `.env`, or there is a typo.
- Nothing arrived: the first check only remembers entries. Set `FirstRunSend` or wait for
  a new entry.
- `--dry-run` shows 403: the site blocks bots, see [Level 3](#level-3-hard-sites-that-block-bots-cloudflare).

## Level 2: Medium (several channels, threads, filters, Telegram)

```json
{
  "Settings": {
    "MaxConcurrentChannels": 2,
    "FirstRunSend": 1,
    "Diagnostics": true
  },
  "ChannelDefaults": {
    "Webhook": "${DISCORD_WEBHOOK}",
    "TimeChecker": 15
  },
  "Telegram": {
    "BotToken": "${TELEGRAM_BOT_TOKEN}",
    "ChatID": "${TELEGRAM_CHAT_ID}",
    "Enabled": false
  },
  "channels": {
    "news": {
      "Thread": "1419684809055272960",
      "RSS": ["https://wiadomosci.onet.pl/.feed", "https://lowcygier.pl/rss"],
      "Filters": { "Exclude": ["sponsorowany"], "MaxAgeHours": 24 }
    },
    "cs2": {
      "Thread": "1424422020971499670",
      "RSS": [
        "https://store.steampowered.com/feeds/news/app/730",
        "https://steamdb.info/api/PatchnotesRSS/?appid=730"
      ],
      "TimeChecker": 60
    },
    "github": {
      "Thread": "1419683936510148810",
      "RSS": ["https://github.com/yhymid/XFeeder/commits/main.atom"],
      "Telegram": { "Enabled": true },
      "Filters": { "Exclude": ["/^Merge (pull request|branch)/"] }
    }
  }
}
```

### What to turn on so it works well

| What | Why |
|------|-----|
| **Named channels** (`"news": {…}` instead of a list `[…]`) | The history of sent entries depends only on the name, so nothing has to be carried over when the webhook, the thread or the feed list changes. In list channels `[…]` XFeeder carries the history over to the changed channel. |
| **`ChannelDefaults`** | You write the shared webhook and interval once; a channel can override them (`cs2` has 60 min). |
| **`Thread`** | The webhook writes into a thread or forum post instead of the channel itself. Thread ID: right-click the thread → *Copy ID* (turn on developer mode in Discord's settings). A webhook of a **forum channel** needs no `Thread`: each entry opens a post there. |
| **`MaxConcurrentChannels: 2`** | A slow channel (e.g. a site fetched through the browser) does not hold up the others. |
| **`Filters`** | Drop unwanted entries (`Exclude`) or let only matching ones through (`Include`). Details in [2.3](#23-filters-filtering-entries). |
| **`Telegram`** with `"Enabled": false` in the main section | **Important:** when the main section has a token and a chat but no `Enabled: false`, **every** channel posts to Telegram. Here Telegram is off globally and on only in `github`. |
| **`Diagnostics: true`** | A `diagnostics/summary-*.md` report every 15 minutes: how long the path from publication to Discord takes, which feeds are slow and which can be checked more often. Needs a restart. |

### How to choose `TimeChecker`

- The delay is **half the interval** on average: with 15 min an entry waits about 7 minutes.
- GitHub, Steam and SteamDB feeds usually answer "not modified" (304), so frequent checks
  cost almost nothing.
- SteamDB caches its answer for an hour: checking more often than every 60 min gains nothing.
- Rarely updated feeds (game patches, commits) can use 30–60 min; news 5–15 min.
- `Settings.AdaptivePolling` picks a shorter interval per feed automatically (see
  [4](#4-settings-general-settings)).
- The diagnostics report shows for each feed how often it publishes (`publishes every`)
  and suggests which one can be checked more often.

## Level 3: Hard (sites that block bots, Cloudflare)

Some sites reject programs that are not a browser. Most often it is Cloudflare (a "Just a
moment…" or "Verify you are human" page). XFeeder then gets a 403 error instead of the
feed. The solution: **Scrapling**, fetching with a real browser (Chromium) that passes
Cloudflare's check on its own.

### Step 1. Make sure the site really blocks

Check **from the server XFeeder runs on** (blocks often depend on the IP address):

```sh
curl -sI -A "Mozilla/5.0" https://boop.pl/rss | grep -iE "^HTTP|^server|^cf-mitigated"
```

| Result | Meaning |
|--------|---------|
| `HTTP/2 200` | The site does not block. The problem is elsewhere (wrong URL, not a feed). |
| `HTTP/2 403` + `cf-mitigated: challenge` | A Cloudflare challenge. Go on. |
| `HTTP/2 403` + `server: cloudflare`, no `cf-mitigated` | Cloudflare blocks (a firewall rule). A browser may help, but not necessarily. |
| `403` / `429` / `503` without Cloudflare | Another protection (DataDome, Akamai, Sucuri…) or a rate limit. |

In XFeeder's log this shows as a 403 or
`returned a challenge/block page; no entries this time`.

### Step 2. Install Scrapling (once)

In the folder with `config.json` (details in [`scrapling/README.md`](../scrapling/README.md)):

```bash
python3 -m venv scrapling/.venv
scrapling/.venv/bin/pip install --no-deps -r /path/to/repo/scrapling/requirements.lock.txt
scrapling/.venv/bin/python -m playwright install chromium
scrapling/.venv/bin/python -m patchright install chromium
```

Restart XFeeder. With `Logs` on, the log shows
`[Scrapling] Runtime available (scrapling 0.4.x)`.

### Step 3. The simplest setup: the browser only when needed

```json
"Scrapling": {
  "AutoFallback": false,
  "PerUrlConfig": {
    "https://boop.pl/rss": { "fallback": true, "mode": "stealthy-fetch" }
  }
}
```

The URL in `PerUrlConfig` must be **exactly the same** as in the channel.

What happens then:
1. XFeeder fetches the feed with a plain request (a fraction of a second).
2. When it gets 403/429/503 or a challenge page, it opens the browser in `stealthy-fetch`
   mode.
3. `stealthy-fetch` solves the Cloudflare challenge itself (`solveCloudflare` is on by
   default in this mode, and the timeout is raised to 60 s).

> **It also works without `PerUrlConfig`:** `AutoFallback` is `true` by default, so every
> blocked feed moves to the browser on its own. `AutoFallback: false` + `fallback` for
> specific URLs gives you control over where the browser is used (it is slow and uses a
> few hundred MB of RAM).

### Step 4. The site always blocks: the browser right away

When a plain request never gets through, there is no point trying it:

```json
"https://boop.pl/rss": { "enabled": true, "mode": "stealthy-fetch" }
```

| `PerUrlConfig` | Plain request | Browser | For which sites |
|----------------|---------------|---------|-----------------|
| `"fallback": true` | first | only when blocked | block sometimes, or stopped blocking |
| `"enabled": true` | never | always | always block |
| `"enabled": false` | always | never | never use the browser for this URL |

Measured in production: boop.pl through the browser takes about 26 s per check; gry-wideo.pl
stopped blocking, so with `fallback` it went from 10.5 s down to 0.3 s. With
`Scrapling.ReuseClearance: true` (temporary, see [9.2](#92-main-settings)) boop.pl takes
8–11 ms after the browser's first pass.

### Step 5. The browser gets through, but entries are missing or incomplete

The site loads its content with a delay. Add waiting:

```json
"https://gry-wideo.pl/rss": {
  "fallback": true,
  "mode": "stealthy-fetch",
  "wait": 8000,
  "networkIdle": true
}
```

| Option | When |
|--------|------|
| `"wait": 8000` | The content appears after a few seconds (time in ms). |
| `"networkIdle": true` | Wait until the page finishes loading data. |
| `"waitSelector": ".post"` | Wait for a specific element of the page. |
| `"timeoutMs": 90000` | A slow site or a long challenge: more time (ms). |

If the URL is a plain page and not a feed, add `htmlParseOptions` with CSS selectors for the
entries (see [9.5](#95-htmlparseoptions-a-page-without-a-feed)).

### Step 6. Still blocked: diagnosis

1. Turn on explanations in the log:
   ```json
   "Scrapling": { "AntiBot": { "LogDecisions": true }, "PerUrlConfig": { … } }
   ```
   The log then shows `Mode stealthy-fetch looks blocked for … score=…` and the reasons.
2. Try further options in `PerUrlConfig` (one at a time):
   - `"realChrome": true`: real Chrome instead of Chromium (must be installed);
   - `"locale": "pl-PL"`, `"extraHeaders": {"Accept-Language": "pl"}`: looks like a local
     user;
   - `"proxy": "http://user:password@host:port"`: a different IP address, when the site
     has blocked the server's IP.
3. An alternative: the external FlareSolverr or Byparr solver (usually in Docker), see
   [`Solver`](#10-solver-flaresolverr--byparr):
   ```json
   "Solver": { "Url": "http://127.0.0.1:8191", "Feeds": ["https://boop.pl/rss"] }
   ```

### Step 7. Performance with the browser

| Setting | Why |
|---------|-----|
| `"Settings": { "MaxConcurrentChannels": 2 }` | A channel waiting 30 s for the browser does not hold up the other channels. |
| `"network": { "maxConcurrentScraplingRequests": 1 }` | At most one browser at a time: less RAM on a small server. |
| `fallback` instead of `enabled` | The browser only when it is really needed. |
| Do not use `ForceGlobal: true` | The browser for every feed: dozens of times slower. |

**False alarms.** A healthy RSS/Atom feed is not scanned for texts like "captcha", so an
article about captchas does not trigger the browser. When some ordinary HTML page is wrongly
treated as a block, raise `AntiBot.MinConfidence` (default 40, range 0–100) for that URL in
`PerUrlConfig[…].antiBot`.

### Other advanced things

- A Discord channel as a source of entries: [section 6](#6-auth-and-a-discord-channel-as-a-source).
- GitHub issues, pull requests, releases and branches: [6.1](#61-the-github-api-as-a-source-authgithubtoken).
- A proxy for all requests: [section 7](#7-proxy).
- Bandwidth limits, timeouts, blocking private addresses: [section 8](#8-network-limits-and-timeouts).

---

# Part 2: every setting

Contents:

1. [Secrets and `.env`](#1-secrets-and-env)
2. [Channels](#2-channels)
3. [`ChannelDefaults`](#3-channeldefaults-shared-channel-settings)
4. [`Settings`](#4-settings-general-settings)
5. [`Telegram`](#5-telegram)
6. [`Auth` and a Discord channel as a source](#6-auth-and-a-discord-channel-as-a-source)
7. [`Proxy`](#7-proxy)
8. [`network`](#8-network-limits-and-timeouts)
9. [`Scrapling`](#9-scrapling-a-browser-for-sites-that-block-bots)
10. [`Solver`](#10-solver-flaresolverr--byparr)
11. [Commands and environment variables](#11-commands-and-environment-variables)
12. [Checking the config and common problems](#12-checking-the-config-and-common-problems)

## 1. Secrets and `.env`

A value that is entirely `"${NAME}"` is replaced with the variable `NAME`:

1. first from the process's environment variables,
2. then from the `.env` file **next to `config.json`**.

| In the config                           | Result                                     |
|-----------------------------------------|--------------------------------------------|
| `"Webhook": "${DISCORD_WEBHOOK}"`       | the value from `.env`                      |
| `"Webhook": "https://…/${TOKEN}"`       | **does not work**: only a whole value is replaced; `--check-config` reports it |
| `"${MISSING}"` (no such variable)       | empty text; `--check-config` reports it    |

Rules:
- Variable names: letters, digits and `_`, not starting with a digit.
- In `.env`, one variable per line: `NAME=value` (or `export NAME=value`). Quotes around the
  value are removed, lines starting with `#` are skipped.
- Keep webhooks and tokens in `.env`, not in `config.json`. Do not commit `.env` to git.

## 2. Channels

### 2.1 Channel groups: a list or names

Channels live in keys whose name starts with `channels` (`channels`, `channels2`,
`channelsNews`…). Each group can be a **list** or an **object with names**:

```json
{
  "channels": [
    { "Webhook": "${HOOK_A}", "RSS": ["https://a.example/feed"] },
    { "Webhook": "${HOOK_B}", "RSS": ["https://b.example/feed"] }
  ],
  "channelsNamed": {
    "news":  { "Webhook": "${HOOK_NEWS}",  "RSS": ["https://news.example/rss"] },
    "steam": { "Webhook": "${HOOK_STEAM}", "RSS": ["https://store.steampowered.com/feeds/news/app/730"] }
  }
}
```

| Kind of group       | Channel name in logs | History of sent entries (`cache.json`) |
|---------------------|----------------------|-----------------------------------------|
| list `[...]`        | `channels#1`, `channels#2`… | a key computed from the webhook, thread and feed list |
| object `{"name": …}` | `news`, `steam`     | the key `group:name`, fixed             |

> **Important:** in a list group, changing `Webhook`, `Thread` or the feed list gives the
> channel a new history key; in a named group a new name does, and in both a new name of the
> group. A channel that reads the same feeds and posts to the same places as before is the same
> channel under any name, also when two exchange theirs or one gets a name that was in use long
> ago. One that was edited as well takes over what its feeds had before the config changed. So
> nothing is posted twice or lost: channels can be edited, renamed, moved, merged and split, a
> list can become named channels. This works for 24 hours after a channel
> left the config; one that comes back later in another form starts anew (`FirstRunSend`), as
> it would otherwise post everything its feeds published since. Two things start a new history
> for a feed: another address, and adding it to a channel that has a history already. An address
> that is only corrected is not another one: the one the log names after a permanent redirect
> ("has moved permanently to …"), or `https` for `http`, `www.` and the last slash more or less.
> A fixed key of your own can be set with `ID` / `CacheKey` (see below).

Shorthands: instead of an object, a channel can be just a URL or a list of URLs. Then all
other settings (e.g. `Webhook`) must come from [`ChannelDefaults`](#3-channeldefaults-shared-channel-settings):

```json
"channels": [
  "https://example.com/feed.xml",
  ["https://a.example/rss", "https://b.example/rss"]
]
```

### 2.2 Channel settings

| Setting        | Type                   | Default   | What it does |
|----------------|------------------------|-----------|--------------|
| `Label` | text | – | The name shown in logs and the dashboard, e.g. `"Changelog"`. Not part of the history key: it can be changed at any time. |
| `Enabled`      | `true` / `false`       | `true`    | `false` pauses the channel: nothing is fetched or posted, "Check now" in the dashboard still checks it once. Its history stays, so when it goes on it posts what its feeds still list and it has not posted yet (`RequestSend` at a time), as after a pause of XFeeder itself. The dashboard's channel page has a **Pause** button. |
| `RSS` / `Feeds` / `URLs` / `Sources` | a list of URLs (or one URL) | – | The channel's feeds. The four names mean the same; if you use several, the lists are joined and duplicates removed. |
| `Webhook`      | text                   | –         | The Discord webhook entries go to. |
| `Thread`       | text or number         | –         | ID of the thread or forum post the webhook writes to (the thread must be in the webhook's channel). |
| `ForumTags`    | list of IDs (or one, or text with commas) | – | For a webhook of a forum or media channel without a `Thread`: each entry opens a post of its own there, named after the entry's title (`Settings.ForumPosts`), and it gets these tags, at most five. A forum that demands a tag takes no posts without them. Discord's app does not show the ID of a tag; a bot sees it in the channel's `available_tags` (`GET /channels/<channel id>`). |
| `Username`, `AvatarUrl` | text, URL | the webhook's own | The name and the picture over the channel's posts on Discord, so channels that write through one webhook can be told apart: `"Username": "Okazje"`. `{site}` is the host of the entry's article, `{author}` and `{subject}` (the game or the repository) are the entry's too: with `"Username": "{site}"` and `"AvatarUrl": "https://www.google.com/s2/favicons?domain={site}&sz=128"` each post comes from its site, with the site's icon (Google's service, which Discord asks for the picture). At most 80 characters; Discord takes no name with "discord" or "clyde" in it: such a post has the webhook's name. A digest has what its entries have in common. An edit does not change them. Slack and Mattermost have [their own](#25-slack-mattermost-and-a-json-webhook). Also in `ChannelDefaults`. |
| `Slack` / `Mattermost` | URL or object | – | A Slack or Mattermost incoming webhook the entries also go to, see [2.5](#25-slack-mattermost-and-a-json-webhook). |
| `JsonWebhook`  | URL, or `{ "Webhook", "Body", "Headers" }` | –         | Every entry is also POSTed as JSON to this address, plain or in the form that ntfy, Gotify, Teams and others want, see [2.5](#25-slack-mattermost-and-a-json-webhook). |
| `TimeChecker`  | number (minutes)       | `30`      | How often to check the channel. A value ≤ 0 or an invalid one = 30. |
| `RequestSend`  | number                 | `5`       | At most how many entries to send per check and per feed. The rest waits for the next check. |
| `FirstRunSend` | number ≥ 0             | from `Settings.FirstRunSend`, else `0` | How many of the newest entries to send when a feed is seen for the first time. The rest are only marked as seen. A feed that has no entries yet (a new blog, a repository without releases) gets its first ones posted. |
| `DigestFrom`   | number ≥ 2             | –         | Many new entries at once as one message: with `4`, a check that finds four or more new entries of one feed sends Discord and Telegram one message that lists them (title linked to the entry, oldest first; more than one message holds go into several, 200 in one check and the rest with the next) instead of a post for each: ten games added to Game Pass, a site that publishes its whole day at noon, what came in while XFeeder was off. Its first line says what came and from where: `🗂️ 15 new commits · yhymid/XFeeder · Beta`, `🗂️ 8 new games · Steam`. Fewer are posts as usual. `RequestSend` does not limit the list. Slack, Mattermost and JSON webhooks get the usual posts, and so do Discord and Telegram when they refuse the message. Also in `ChannelDefaults`. |
| `DigestAt`     | time, or a list of them | –         | Everything new as one message at set times: `"18:00"`, `["08:00", "18:00"]`, `"Fri 18:00"` (once a week; `Mon` to `Sun`). The feeds are checked as always and nothing is posted in between; what came in is kept, also over a restart. The message lists all entries, title linked to the entry: feeds with several under their name, in the order of the channel, then the rest, each with its site (or its game, its repository, its channel on YouTube); a free game, a sale, a release or an event also says until or from when, and what it costs now. A long list is several messages, a single new entry the usual post. Slack, Mattermost and JSON webhooks get the usual posts at that time. If XFeeder was off then, the message comes after its start; if Discord could not be reached, it comes when it can be, with everything new until then. What is a state and no news (giveaways, warnings in force, prices, who is live) is asked for at that time only. "Check now" sends the message at once. The times are the machine's (the `TZ` variable, `/etc/localtime`); with an offset of its own: `{ "At": "18:00", "UtcOffset": "+01:00" }`. `QuietHours` do not count then, but `"Silent": true` in them. Also in `ChannelDefaults`. |
| `Filters`      | object                 | –         | Entry filter, see [2.3](#23-filters-filtering-entries). |
| `Replace`      | list                   | –         | What a site writes into every post goes, or gets other words, see [2.6](#26-replace-what-a-site-writes-into-every-post). Also in `ChannelDefaults`. |
| `Ping`         | role ID or object      | –         | Mention a role, users or @everyone above Discord posts, see [2.4](#24-ping-mentions). |
| `OgImage`      | `true` / `false`       | `false`   | An entry without an image gets the one its article page names for link previews (`og:image`, else `twitter:image`). One request per article (public addresses only, the first 256 KB, 8 s at most), remembered for 6 hours. Also in `ChannelDefaults`. |
| `FullText`     | `true` / `"short"` / `false` | `false`   | An entry with little text of its own (under 200 characters: a title-only feed), one whose text the feed cut off ("[…]", the usual excerpt of WordPress) and every entry of a feed that only has summaries (five texts or more, none as long as 1,000 characters and none with a link, a heading or a list) get the text of their article page as the post body; a summary that the article does not say itself stays above it; the page of a scientific paper gives its abstract; an entry without text whose page has no article (a game, a program, a map) gets what the page says about itself (`"short"`: only entries with little text, only articles). An entry that leads to a part of a page (`…/release-notes/#v2`) gets that part; one of many versions on one page, and one whose page says no more than its feed (GitHub, drivers, packages, Telegram, Bluesky, YouTube), keeps its own text. The lists of news of Blizzard, Riot, EA, Ubisoft, Epic, Rockstar and AMD have summaries at most, so their entries always get what the page has; that of Minecraft, AION 2 and Wuthering Waves comes from the file behind the page. The article: the page's `<article>` (or `main`, or the usual article-body classes), else the block with the most paragraph text, else the text the page gives to search engines (`articleBody`, not of paid articles); headings, paragraphs, lists, quotes and code with their links, its videos as links, without menus, tags, share buttons, author boxes, the date and author under the title, comments, requests to subscribe or follow, picture credits, links to other articles and what the site's last articles said, too (`Settings.TidyPosts: false` keeps them). A deal of the Pepper sites (pepper.pl, mydealz.de, hotukdeals.com, dealabs.com and the others) has its whole text, the code, the discount against the next best price, when it begins (if it has not yet) and ends, and what the delivery costs. One request per article (public addresses only, the first 1 MB, 10 s at most), remembered for an hour. Also in `ChannelDefaults`. |
| `FoldText`     | `true` / number / `false` | `false` | A long text unfolds in its Discord post: its beginning is in view, and "Read more" under it shows the rest in the same message, for whoever presses it. So a channel of long posts can still be looked through. `true` = about 600 characters in view, a number = so many (100–3000). The text is parted where a paragraph ends, or a line; a heading goes with what stands under it, and its name stands under "Read more". As much of the text as a message can hold is there then (3,500 characters, whatever `PostText.Length` says). Short texts stay as they are, and so does a post with a `Template.Discord`. Discord has this since December 2026; an app that is older may not show it. For Telegram there is `<blockquote expandable>` in `Template.Telegram`. Also in `ChannelDefaults`. |
| `YouTubePlayer` | `true` / `false`      | `false`   | A YouTube video can be watched in its Discord post: title, channel and time, then Discord's own player for the link, which shows up a second or so after the post. Shorts and live streams, too. Only a classic message gets a player, so the post has no frame, no picture of its own and no button. A mention of `Ping` stands above it. Telegram makes its player by itself. Also in `ChannelDefaults`. |
| `AudioPlayer`  | `true` / `false`       | `false`   | An episode of a podcast, or an article read aloud, can be listened to in its Discord post: title, text, author and time, then Discord's own player for the sound file, which shows up a few seconds after the post. Discord has it since November 2026. Only a classic message gets a player, so the post has no frame, no picture and no button, and its text has at most about 1,700 characters. Without the option such a post has a button "Listen (52 min)", which opens the file in the browser. Not with a `Template.Discord`. Also in `ChannelDefaults`. |
| `Silent`       | `true` / `false`       | `false`   | Posts arrive without a notification: no push and no sound on Discord and Telegram, a Discord mention still marks the channel. Not for Slack, Mattermost and JSON webhooks. Only at night: `QuietHours` with `"Silent": true`. Also in `ChannelDefaults`. |
| `QuietHours`   | `{ "From": "23:00", "To": "07:00" }` | –         | The channel is not checked automatically in this window, so nothing is posted then; the first check after it sends what came in meanwhile (`RequestSend` per feed still limits it). The times are the machine's local time (the `TZ` variable or `/etc/localtime`; in Docker set `TZ`), or add `"UtcOffset": "+01:00"` (a fixed offset, no daylight saving). A window may cross midnight. "Check now" in the dashboard and `--once` check anyway. A feed that keeps only a few entries can drop some before the window ends (the lists of deals of Pepper and mydealz go back one to four hours). With `"Collect": true` the feeds are checked in the window, too: nothing is posted, what they have is kept, also over a restart, and all of it is posted when the window ends (`RequestSend` does not hold it back). What is a state and no news (giveaways, warnings in force, prices, who is live) is asked for at the end only. With `"Digest": true` that first check sends Discord and Telegram one message listing the new entries of all the channel's feeds (title linked to the entry, author or site; oldest first, at most 50, with `Collect` all of them, a long list in several messages) instead of a post for each; a single new entry still gets its usual post, Slack, Mattermost and JSON webhooks get the usual posts. When Discord or Telegram cannot be reached, the digest is tried again at the next checks, and with `Collect` the feeds are checked and kept until it is through; the entries of one that is refused are posted as usual. With `"Silent": true` nothing waits: the channel is checked and posts as always, and its posts in the window arrive without a notification (then there is no digest). Also in `ChannelDefaults`. |
| `Template`     | `{ "Discord": "📰 **{title}**\n{text}", "Telegram": "<b>{title}</b>\n\n{text}" }` | –         | The text of the channel's feed posts in its own words: `{title}`, `{text}` (the post text the usual layout shows), `{link}`, `{author}`, `{site}` (the link's host), `{subject}` (the game or repository, see `Settings.PostSubject`), `{date}` (in each reader's time zone), `{categories}`, `{offer}` (a free game's offer line). Values are escaped for the destination, so a title cannot change the layout. A line whose placeholders are all empty is left out (with Telegram, a tag it opens or closes for other lines stays); other text, and an unknown `{word}`, stays. The image, the buttons and the Steam/SteamDB line stay; YouTube videos, Discord messages and Steam PICS changes keep their layouts. A template that gives no text, a Telegram text over 4096 characters, or HTML that Telegram refuses (a tag that is not closed, `<br>`, a bare `<`) falls back to the usual layout; `--check-config` names what is wrong with the HTML. `xfeeder rerender` uses the current template. Also in `ChannelDefaults`. |
| `ImageProxy`   | URL prefix or `false`  | `Settings.ImageProxy` | This channel's image relay, or `false` for none; see `Settings.ImageProxy`. `ImageProxyHosts` likewise. |
| `Telegram`     | object                 | –         | Telegram settings for this channel, see [Telegram](#5-telegram). |
| `Discord`      | object                 | –         | A Discord channel as the **source** of entries, see [section 6](#6-auth-and-a-discord-channel-as-a-source). |
| `AdaptivePolling` | `false` / object    | from `Settings` | Per-feed interval for this channel, see [4](#4-settings-general-settings). |
| `ID` / `Key` / `CacheKey` | text        | –         | A fixed history key of your own for the channel (instead of the computed one). |

Channel requirements (checked by `--check-config`):
- at least one source: a feed (`RSS`…) or `Discord`;
- at least one destination: `Webhook` or a complete Telegram (`BotToken` and `ChatID`).

#### Which addresses work as a feed

| Source | Example | Notes |
|--------|---------|-------|
| RSS / Atom | `https://example.com/feed.xml` |
| JSON Feed / JSON API | `https://example.com/feed.json` |
| YouTube channel | `https://www.youtube.com/feeds/videos.xml?channel_id=UC…`, or the channel's page: `https://www.youtube.com/@name` (also `/channel/UC…`, `/c/…`, `/user/…`); a tab of it for part of the uploads: `…/videos` (videos without Shorts), `…/shorts`, `…/streams`; a playlist: `https://www.youtube.com/playlist?list=…` | A page is read as its feed (`/channel/UC…/videos` is `?playlist_id=UULF…`, `/shorts` `UUSH…`, `/streams` `UULV…`). An `@name`, `/c/` or `/user/` page does not show the channel id, so it is fetched once (about 2.5 MB) and the feed it names is used from then on, also after a restart (`Settings.FindFeeds`). The history follows the feed's address, so changing a page address to its feed address keeps it. A Short (the feed links it as `/shorts/<id>`) gets the category `Shorts`; `"Filters": { "Exclude": ["/^Shorts$/"], "Fields": ["categories"] }` leaves Shorts out. |
| WordPress site (REST API) | `https://wordpress.org/news/wp-json/wp/v2/posts?per_page=10&_embed` (without pretty links: `https://example.com/?rest_route=/wp/v2/posts&_embed`; filters: `categories=12`, `tags=`, `search=`) | Read by its own parser: the title without entities, the excerpt, the article's text (`Settings.PostText`), the featured image, the author and the categories (`_embed` brings them in the same answer). The site's RSS works too, without the image and author. |
| GitHub commits | `https://github.com/user/repo/commits/main.atom` |
| GitHub issues, PRs, releases, branches | `https://api.github.com/repos/user/repo/releases`, see [6.1](#61-the-github-api-as-a-source-authgithubtoken) |
| A game's Steam news | `https://store.steampowered.com/feeds/news/app/730`, with `/?l=polish` at the end in Polish where the studio translates its news (Valve, CD PROJEKT RED, Rockstar), else in English. The entries are the same ones, so nothing is posted again when the address gets it. For all games at once: `Settings.SteamLanguage` |
| A game's Steam news, sorted into patches and news | `https://store.steampowered.com/events/ajaxgetadjacentpartnerevents/?appid=730&count_before=0&count_after=5&lang_list=0`: same posts and ids as the RSS (history is kept per URL, so after switching, `FirstRunSend` keeps old posts from being sent again), but every entry gets the category `Patch`, `Major update`, `Beta`, `Release` or `News`, and broadcasts are left out. Patch notes of a build on a beta or test branch (`public-beta`, `latest_experimental`, …) are `Beta`. A free trial (a "Play for Free" weekend, event type 31) stays `News` and also gets `Free trial`; every entry also has its raw type, `event_type:<n>`. The date is when the post was published, not when an event starts. `count_after=5` halves the download (the newest 5 posts). `lang_list=12`: in Polish where there is a translation; the categories stay. Patches only: `"Filters": { "Include": ["Patch", "Major update"], "Fields": ["categories"] }`. The images come from the post itself. Steam does not document this address; the RSS above is the way back. |
| Steam builds and branches, from Steam itself | `steampics://730`: a new `public` build (category `Build`, linked to SteamDB's patch notes page, the same link as SteamDB's RSS; history is kept per URL, so after switching `FirstRunSend` keeps old posts from being sent again), a branch added or removed (`Branch added` / `Branch removed`, e.g. CS2's `1.42.0.0`) and a new build on another branch (`Branch build`). Needs neither another program nor an account: XFeeder asks Steam itself, about every `steampics://` URL of the config at once and at most every 10 minutes, or within seconds with `"SteamPics": { "Live": true }`. The first answer gives one entry, the current build, which the first check marks as seen (or sends with `FirstRunSend`). Settings: [`Settings.SteamPics`](#settingssteampics). Some games Steam hides (Deadlock, Risk of Rain 2, NARAKA on 2026-11-23): they give no entries without [their access token](#settingssteampics), so keep the store feed for them. Use this instead of `steamdb.info/api/PatchnotesRSS/`, which SteamDB asks people not to poll. |
| Free games (Epic, Steam, GOG) | Epic: `https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=PL&allowCountries=PL` (games free now, and the next ones as `Upcoming`; such a game comes again when it is free, `Settings.GiveawayStarts`). Steam (free to keep): `https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={"query":{"start":0,"count":50,"filters":{"price_filters":{"min_discount_percent":99},"type_filters":{"include_apps":true,"include_dlc":true}}},"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_basic_info":true,"include_assets":true,"include_all_purchase_options":true}}`. GOG: `https://catalog.gog.com/v1/catalog?limit=48&price=between:0,0&discounted=eq:true&productType=in:game,pack,dlc&countryCode=PL&locale=en-US&currencyCode=PLN&order=desc:trending&page=1` (what costs nothing in the catalog and the game that GOG gives away on its front page; only that one: `https://www.gog.com/#giveaway`; without it: `#catalog` behind the address). Only games that are free and normally paid are posted (no sales, demos or free-to-play). The post shows "🎁 Free now · until …" in each reader's time zone, the normal price struck through, and a `Claim` button (an upcoming offer gets `Open`, since it cannot be claimed yet). Categories: `Free now` or `Upcoming`, plus `Epic Games`, `Steam` or `GOG`, and `DLC` for add-ons (Steam often gives away DLC only: drop it with `"Filters": { "Exclude": ["/^DLC$/"], "Fields": ["categories"] }`). These are the stores' own backends, not documented APIs; a day with no free game is an empty feed. A game that Epic or Steam gives away again after 30 days or more is posted again; the same goes for the front page of GOG, but its catalog gives no dates, so a second offer there is not. Epic's answer is cached for about 30 minutes, so checking more often than that gains nothing. Epic's holiday mystery games (December) have no price but are posted too: the game of the day as `Free now`, the next one as `Upcoming` when it has its name, about an hour before (while it is only "Mystery Game 11", with the category `Mystery`, there is no post on it unless `GiveawayStarts` is `false`). Steam free weekends of chosen games: `https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={"ids":[{"appid":236390},{"appid":1172470}],"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_basic_info":true,"include_assets":true}}` (the appids to watch). A game Steam lets everyone play for free for a few days is posted as `Upcoming` with `Free weekend` before it starts, and as `Free weekend` when it does, with "🎁 Free weekend · until …" and an `Open` button (the game stays paid: no price struck through, no `Claim`); its next free weekend is posted again. Not in `Free now`, so a giveaway channel filtered on `Free now` does not get them. |
| When Steam has a sale: the four in the whole store, Next Fest, and the fests for one kind of games | `https://partner.steamgames.com/doc/marketing/upcoming_events` | The calendar that Valve keeps for developers, months ahead. An event is a post when it begins, with the day and hour it ends; the sales in the whole store and Next Fest also when their days are known, change, or are called off. Categories to filter by: `Sale`, `Next Fest`, `Fest`, and `Started`, `Announced`, `Cancelled`: `"Filters": { "Include": ["/^(?:Sale\|Next Fest)$/"], "Fields": ["categories"] }` leaves out some twenty small fests a year. `"TimeChecker": 60` is plenty. |
| Events of a calendar: matches, races, concerts, meetings, days off | The address of its `.ics` file, also `webcal://…` and the page of a public Google calendar: `https://ics.fixtur.es/v2/league/ekstraklasa.ics#before=1h` | A post when an event begins; `#before=1h` = an hour before, `#new` = when it comes into the calendar. The worker wakes up for it. Everything about it: [calendars.md](calendars.md) |
| Somebody goes live on Twitch | The page of the channel: `https://www.twitch.tv/gamesdonequick` | A post when a broadcast begins: "🔴 GamesDoneQuick is live: …", with its title, the category (a game), a still and since when. A stream that breaks and is back within half an hour is the same one. No account, no key: the page says it for search engines. A check is some 90 KB, so give such channels a `"TimeChecker": 5` of their own instead of the shortest one. Categories to filter by: `Live` and the game, `"Include": ["Counter-Strike"], "Fields": ["categories"]`. The last videos or clips of a channel: the same address with `#list`. |
| Giveaways and free weekends on Steam, of every game | `steampics://free`, or `steampics://free?cc=pl` with the prices and offers of one country. From Steam itself: to it such an offer is a package that changes when its time comes, and XFeeder asks which packages changed. So it finds the free weekend of any game, not only of those it is told to watch, and with `"SteamPics": { "Live": true }` some seconds after the start. The entries are the same as those of the Steam addresses above (`Free now`, `Free weekend`, `Upcoming`, `DLC` in the categories), so a channel with both posts an offer once. The first check looks back about ten hours. Steam remembers half a day: offers that begin while XFeeder is off for longer are not found. Settings: [`Settings.SteamPics`](#settingssteampics). |
| Discounts (Steam, GOG) | One Steam game: its store page with `#sales` at the end, `https://store.steampowered.com/app/1245620/ELDEN_RING/?cc=pl#sales` (`cc`: the country of the price, US without it; `l=polish`: the language of the text). From 50 % up: `#sales=50`. Several games: the `GetItems` address above with their ids and `#sales`. What Valve shows on the store's front page (the daily deals and the ten best-selling discounts): `https://api.steampowered.com/IStoreMarketingService/GetItemsToFeature/v1/?input_json={"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_assets":true,"include_basic_info":true},"include_dailydeals":true,"include_top_specials_count":10}#sales`. Popular games on sale: the `Query` address above with `"min_discount_percent":50` and `#sales`, or GOG's catalog without `price=between:0,0`: `https://catalog.gog.com/v1/catalog?limit=20&order=desc:trending&discounted=eq:true&productType=in:game,pack&countryCode=PL&currencyCode=PLN&locale=pl-PL#sales=80` | One post per sale: "ELDEN RING −35%: 161,85 zł", with the regular price and, on Steam, the end of the sale; category `Sale`. Free games come as in the row above. Where a game was as cheap within the last 30 days, Steam itself shows no discount in the EU: the post says so. A sale that is on when the address is added counts as seen (`FirstRunSend`). |
| What Steam shows its players: sales, weekend deals, new games | `https://api.steampowered.com/IMarketingMessagesService/GetActiveMarketingMessages/v1/?country=PL&anonymous_user=true` (`&l=polish`: the language of the pictures) | The messages of the window that Steam opens at its start: the beginning of a sale, a weekend or midweek deal, a free weekend, a new game, a playtest. Few, and chosen by Valve. Each with its picture and its end; the category says what it is (`Weekend deal`, `Free weekend`, `Now available`, `New game`, …). |
| The week's best sellers on Steam | The store's page: `https://store.steampowered.com/charts/topselling/PL`, for the whole world `https://store.steampowered.com/charts/topselling/global` (`?l=polish`: the language of the names; `cc=pl`: the prices of the global list) | One post a week, on Tuesday: the ten that earned most (free games by what is bought in them, the Steam Deck, too), with price and discount, where each was the week before (▲ ▼) and what is new (🆕). The picture is that of the best newcomer. |
| The week's most played games on Steam | The store's page: `https://store.steampowered.com/charts/mostplayed` (`?l=polish`: the language of the names) | One post a week, on Tuesday: the ten with the most players a day, the most of the last day at one time, and where each was the week before. |
| New games of a studio or a series, new add-ons of a game, what players look forward to (Steam) | A page of the store. Of a developer, a publisher or a series, as the link behind its name on a game's page has it: `https://store.steampowered.com/developer/FromSoftware`, `https://store.steampowered.com/publisher/capcom`, `https://store.steampowered.com/franchise/battlefield`. Of one game, with `#new` at its end, for what belongs to it (add-ons, demos, soundtracks): `https://store.steampowered.com/app/1245620/ELDEN_RING/#new`. Of the search, also with `#new`: `https://store.steampowered.com/search/?filter=popularcomingsoon#new` (the thirty announced games that most players put on their wishlist now, so the big announcements), `?filter=popularwishlist#new` (the thirty most wanted of all), `?filter=popularnew#new` (the twenty that sell best among those out for two weeks at most; the lower half only while they are out for less than three days); `&tags=1716` keeps the games with a tag of the store, `&deck_compatibility=3` those verified on the Steam Deck (`2` = playable). `cc=pl`: the country of the prices, `l=polish`: the language of the texts. A question of your own: the `Query` address above with `#new` | A post when a game's page appears in the store (`Coming soon`), when it gets a day or another one (`Release date`, `New release date`) and when it is out (`Out now`, `Early Access`, `Out of Early Access`), with picture, studio, day, price and how it runs on the Steam Deck. That is the first category; one that is no game has another (`DLC`, `Demo`, `Soundtrack`, `Hardware`, …), so `Filters` can leave out the add-ons of a big publisher. What came out more than 60 days ago is not new. Without a key or an account, 1–10 KB a check; a studio's page itself is read once a day. |
| The wishlist of a Steam account: discounts, release dates, releases | The page itself: `https://store.steampowered.com/wishlist/profiles/<17 digits>/` or `https://store.steampowered.com/wishlist/id/<name>/`, with `?cc=pl` (the country of the prices) and `&l=polish` (the language of the texts). A wishlist that only friends may see, which is Steam's default: the address that its "Share" button makes (with `?st=…`), or "Game details" set to public in the [profile's privacy settings](https://steamcommunity.com/my/edit/settings). The filters of the page count, too (`&platform=linux`, `&deck_filters=verified,playable`, `&type_filters=games`, `&tagids=…`), except the highest price. `#sales` at the end: only discounts, `#sales=50`: from 50 % up; `#new`: only dates and releases | A post when a game on the wishlist costs less (as in the row on discounts), is free to keep or for a weekend, gets a release day or another one, and when it is out. No post for what its owner knows: a game that was put on the list with its discount in sight, or after it came out. When a big sale begins, many games cost less at once: the channel's `DigestFrom` makes one message of them. No key and no account; two requests a check, 40 KB for 44 games. The part after `st=` opens the wishlist and is hidden in the logs. |
| The version of a game by Valve | `https://api.steampowered.com/IGCVersion_1422450/GetClientVersion/v1/` (Deadlock; also `570` Dota 2, `440` TF2), or what its game servers need: `https://api.steampowered.com/ISteamApps/UpToDateCheck/v1/?appid=730&version=1` (CS2 as `1.42.0.2`; also `440`, `550` L4D2 and many others) | A post when the number changes: the update is out and the servers want it. Also for Deadlock, whose builds Steam hides, without a token or an account. |
| New achievements of a game on Steam | The page with them: `https://steamcommunity.com/stats/1245620/achievements`, with the number of the game (`?l=polish`: the language of the names) | One post when a game gets new ones, with their names and what they are for (hidden ones a click away): they come with an update or an add-on, now and then some days before one is announced. The first check remembers what the game has. No key or account; 3 to 25 KB a check. |
| Whether a service works: outages and maintenance | Every status page made with Statuspage, by its documented API: `https://status.epicgames.com/api/v2/summary.json` (Fortnite, Rocket League, the store), also `discordstatus.com`, `www.githubstatus.com`, `www.cloudflarestatus.com`, `status.openai.com`, `status.claude.com`, `status.twitch.com`, `status.geforcenow.com`, `www.faceitstatus.com`, `status.playfab.com`, … Riot: `https://status.riotgames.com/lol?region=eun1` (also `valorant?region=eu`, `tft`, `lor`, `wildrift`, `2xko`; `&locale=pl_PL` for a language of its own). PlayStation: `https://status.playstation.com/data/statuses/region/SCEE.json#PL` (Europe; `SCEA` the Americas, `SCEJA` Asia; after `#` the country). Xbox: `https://support.xbox.com/pl-PL/xbox-live-status`. Nintendo: `https://www.nintendo.co.jp/netinfo/en_US/status.json` | A post when something breaks (`🔴 Discord: Message delays`, with what the maker says and which parts are affected), when maintenance is planned (`🔧`, with its times) and when it is over (`🟢 … – fixed`, with how long it took). What breaks at once is one post, and so is what works again. The first check only notes the state. `#incidents` at the end leaves maintenance out (Cloudflare has some every day; `#PL,incidents` for PlayStation). Riot, PlayStation and Xbox in the language of the posts, where they have it. A `Filters` on `categories` keeps one part (`Fortnite`). These pages change without notice: give them a channel of their own with `"TimeChecker": 5` |
| What another channel follows, or all others | `xfeeder://channel/News` (its name or `Label`), `xfeeder://channels` | The feeds of that channel, without writing them down again; when it gets one more, this channel has it too. With `Filters` it is an alert: `"RSS": ["xfeeder://channels"], "Filters": { "Include": ["steam deck"], "ShowMatch": true }` posts whatever names it, in any feed, and shows where. With `DigestAt` it is the list of a day. Nobody is asked again (`ShareFeeds`): the channel takes what the other one has read, as soon as that is something new. Its history is its own, so its first check posts nothing (`FirstRunSend`). A paused channel can hold a list for others. |
| What is wrong with XFeeder and its feeds | `xfeeder://problems` in the `RSS` of a channel, best one of its own. One post for each of these: a feed that has not answered for a day, with the reason (`xfeeder://problems?hours=6`: after six hours), and one more when it answers again; an address that leads to no feed; a feed that answers, but has had nothing new for 45 days and eight times as long as it used to (sites leave a feed behind when they move); a channel whose webhook, thread or chat is gone; a `config.json` that cannot be read, and what in it does nothing; a feed at which XFeeder itself stopped. It is what the worker knows anyway: nobody is asked, so `"TimeChecker": 5` costs nothing. Categories for `Filters`: `Feed`, `Quiet`, `Destination`, `Configuration`, `Stop`, and `Problem` or `Over`; many at once are one message with `"DigestFrom": 4`. Its first check says nothing of what was wrong before: the dashboard lists that. |
| Magnetic storms, which make the aurora visible far from the pole | `https://services.swpc.noaa.gov/products/alerts.json#kp=6` | The alerts of NOAA's Space Weather Prediction Center, as posts that say what to do: a storm that is possible on a day, one that is coming, one that has begun, with its strength (Kp 5 to 9, class G1 to G5), when, and how far south an aurora can be expected; in Polish posts, where in Poland. Of the other messages of the list (80 in a month: radio noise, electrons, a warning that goes on) nothing is posted. `#kp=6` = only from there on: four posts in December 2026. |
| Warnings of weather, water and other dangers | Poland, weather (IMGW): `https://danepubliczne.imgw.pl/api/data/warningsmeteo#krakowski`; rivers: `https://danepubliczne.imgw.pl/api/data/warningshydro#malopolskie`. Poland, all kinds in a voivodeship (RSO: weather, roads, drinking water, air, the police, attacks from the air): `https://komunikaty.tvp.pl/komunikaty/malopolskie/wszystkie`, or one kind (`meteorologiczne`, `hydrologiczne`, `informacje-drogowe`, `ogolne`, `atak-z-powietrza`). Europe, by country (MeteoAlarm): `https://feeds.meteoalarm.org/api/v1/warnings/feeds-czechia#Praha` | A post for each warning: its level as a light (🟡 1, 🟠 2, 🔴 3), what is to come, from when until when in the reader's own time, and where. After `#`, separated by commas: counties and voivodeships by name or by number (`krakowski`, `1206`, `malopolskie`); `level=2` = only from this level on; for MeteoAlarm the name or `EMMA_ID` of a region, and `lang=de` for a language (else that of the posts, English, or the country's). `--check-config` names a region that does not exist. IMGW's lists have 2–10 KB; MeteoAlarm's are large (Poland 0.9 MB, Germany 4.6 MB) and never "not changed", so give them `"TimeChecker": 30` or more. Some offices warn each district on its own, 48 posts for icing in Slovakia: `"DigestFrom": 5` makes one message of them, with a line for all the places of a warning. The data of IMGW are free in private use when the source is named, which the post does. No replacement for the official alarms on your phone (Alert RCB): a machine that is off warns of nothing |
| Games on Linux and the Steam Deck; words on Hacker News; launches into space; rates of the Polish central bank; the air at a station | `https://www.protondb.com/app/1245620`, `https://areweanticheatyet.com/`, `https://hn.algolia.com/?query=rust`, `https://ll.thespacedevs.com/2.3.0/launches/upcoming/?limit=10`, `https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/?format=json`, `https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729` | APIs that XFeeder knows; a rating, a state or a time that is watched posts when it changes and says what it was. What each does, and how to follow any other API: [json-lists.md](json-lists.md) |
| Free games from other stores | `https://www.gamerpower.com/api/giveaways?type=game` ([GamerPower](https://www.gamerpower.com/api-read)): itch.io, GOG giveaways, Steam keys, Ubisoft, EA, Prime Gaming and more. Categories are `Free now`, the platforms (`Itch.io`, `Epic Games Store`, `DRM-Free`, …) and `DLC` for add-ons. It also lists free games of Epic, Steam and GOG; a channel that reads the store as well posts them once, from the source that has them first ([`Settings.OncePerChannel`](#4-settings-general-settings)). Only the store's: `"Filters": { "Exclude": ["/^Epic Games Store$/"], "Fields": ["categories"] }`. GamerPower is free to use with a link back to GamerPower.com: the post's button and site line link to the giveaway page there. At most 10 requests per second. |
| Riot patch notes (League of Legends, TFT, Valorant) | `https://www.leagueoflegends.com/en-us/news/tags/patch-notes/` (also `teamfighttactics.leagueoflegends.com` and `playvalorant.com`, any `/news` page): Riot has no RSS, so XFeeder reads the cards of the page (title, date, image, teaser), the newest 30. Categories are the card's category and tags (`Game Updates`, `Patch Notes`); a card that is a YouTube video (TFT lists them among patch notes) also gets `Video`, so `"Filters": { "Exclude": ["/^Video$/"], "Fields": ["categories"] }` keeps only articles. |
| Legends of Runeterra news | `https://playruneterra.com/api/articles?locale=en-us&offset=0&limit=10` (`locale`: `pl-pl`, `de-de`, …) | The article list the news page loads (the page itself has no data in its HTML). An article links to its page on the site; one that only points elsewhere (a YouTube post) links there, as the site's page redirects. Categories are the category and tags (`Game Updates`, `Patch Notes`); a YouTube video also gets `Video`. `"Filters": { "Include": ["/^Patch Notes$/"], "Fields": ["categories"] }` keeps only patch notes. |
| Blizzard news (World of Warcraft, Diablo II: Resurrected, Diablo III, Diablo IV, Diablo Immortal, StarCraft II, Heroes of the Storm, Overwatch news) | `https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=<id>`, one game per URL: WoW `blt2caca37e42f19839`, Diablo IV `blt795c314400d7ded9`, Diablo III `blt2031aef34200656d`, Diablo II: Resurrected `blt54fbd3787a705054`, Diablo Immortal `blt525c436e4a1b0a97`, StarCraft II `bltede2389c0a8885aa`, Heroes of the Storm `blt2e50e1521bb84dc6`, Overwatch `blt376fb94931906b6f` | Blizzard's own news API (it has no RSS). The 24 newest articles; an article is identified by its id, so an edit is not posted again. Articles of another game than the one in the URL are dropped (the Diablo III feed mixes in Diablo IV). Categories are the game and Blizzard's category; patch notes only: `"Filters": { "Include": ["/patch notes/i"], "Fields": ["title"] }`. The date is the last update (the API has no other). |
| Overwatch patch notes | `https://overwatch.blizzard.com/en-us/news/patch-notes/` (a month: `…/patch-notes/live/2026/12/`) | Blizzard's news API has no patch notes; this page has them, one block per patch. One entry per patch: the title (`Overwatch Retail Patch Notes – December 17, 2026`), the day, the notes, a link to the patch's anchor, and the categories `Patch notes` plus `Retail`, `Experimental` or `Technical test`. Blizzard edits a patch in place after posting it: the edit is not posted again. |
| HoYoverse news (Genshin Impact, Honkai: Star Rail, Zenless Zone Zero) | Genshin: `https://sg-public-api-static.hoyoverse.com/content_v2_user/app/a1b1f9d3315447cc/getContentList?iAppId=32&iChanId=397&iPageSize=5&iPage=1&sLangKey=en-us` (channels `396` info, `397` updates, `398` events); Star Rail: `https://sg-public-api-static.hoyoverse.com/content_v2_user/app/113fe6d3b4514cdd/getContentList?iPage=1&iPageSize=5&sLangKey=en-us&isPreview=0&iChanId=250` (`249` news, `250` notices, `251` events); Zenless Zone Zero: `https://sg-public-api-static.hoyoverse.com/content_v2_user/app/3e9196a4b9274bd7/getContentList?iPageSize=5&iPage=1&sLangKey=en-us&iChanId=296` (`295` news, `296` notices, `297` events) | The API behind the games' news pages (they have no RSS). The newest posts, sorted by date (the API puts pinned posts first); the link is the post on the official site, the image its banner, the categories the channel (`Updates`, `Notices`, …) and the post's tags. The API's times are UTC+8 and are converted. Keep `iPageSize` small: one update note is about 50 KB. Only update notes: `"Filters": { "Include": ["/Update Details/"], "Fields": ["title"] }` (Zenless Zone Zero calls them `Update Announcement`). |
| Wuthering Waves news (Kuro Games) | `https://hw-media-cdn-mingchao.kurogame.com/akiwebsite/website2.0/json/G152/en/ArticleMenu.json` (`en` can be another language folder of the site, e.g. `ja`) | The article list behind the official site (no RSS): the whole archive, of which the 30 newest articles by date are read (pinned FAQs come first in the list). The list has only titles, so a post is the title and the link to the article on the official site, with `FullText` also its text and first picture; categories `Patch notes`, `Maintenance` or `News` from the title. Times are UTC+8 and are converted. Patch notes only: `"Filters": { "Include": ["Patch notes"], "Fields": ["categories"] }`. The game's Steam news (app 3513350) has the full texts. |
| Rockstar Newswire (Grand Theft Auto VI, GTA Online, Red Dead Online, …) | GTA Online: `https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22en_us%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D`; another game: the same with `tagId%3A666` (Grand Theft Auto VI), `736` (Red Dead Online), `591` (Grand Theft Auto V) or `40` (Red Dead Redemption); every post: without `%2CtagId%3A702`; in Polish: `pl_pl` in place of `en_us` (also `de_de`, `fr_fr`, `it_it`, `es_es`, `es_mx`, `pt_br`, `ru_ru`, `ja_jp`, `ko_kr`, `zh_tw`) | The GraphQL API behind the Newswire (a JavaScript page without RSS), which answers a GET with the query in the URL. Copy the URL as it is: the query asks for exactly the fields XFeeder reads, and an unknown field makes the whole answer an error. `limit` is how many posts are read. A post is its title, the link to the article and the game and topic tags as categories (and the game as the author); the list has no text or images. Sorted by date (the list puts a pinned post first); the API's times are UTC. |
| Fortnite, Rocket League and Fall Guys news (Epic) | Fortnite: `https://www.fortnite.com/news.data?lang=en-US` (in Polish `?lang=pl`; one tag: `https://www.fortnite.com/news/tag/battle-royale.data?lang=en-US`, tags as on the news page: `battle-royale`, `fortnite-festival`, `lego-fortnite`, `reload`, `save-the-world`, …); Rocket League: `https://www.rocketleague.com/news.data?lang=en`; Fall Guys: `https://www.fallguys.com/news?lang=en-US` (in Polish `?lang=pl`) | The data twin of the news page (`.data` after the path), which the sites read themselves; there is no RSS. The answer is React Router's turbo-stream encoding, of which only the news route is read. A post is the title, the link to the article, the day (no time, 00:00 UTC) and the card image; Fortnite adds its tags as categories, Rocket League has none (patch notes only: `"Filters": { "Include": ["/Patch Notes/"], "Fields": ["title"] }`). The list has 12 posts plus the featured ones and is sorted by date. Rocket League answers HTTP 403 to clients that are not a browser (checked on 19.12.2026): it needs the Scrapling browser (section 9). Fall Guys' site is built differently: the news page itself holds its 20 newest posts (Next.js data), with the date and time, the card image and the author ("Team Fall Guys"). |
| EA game news (Apex Legends, EA SPORTS FC, …) | Apex Legends updates: `https://www.ea.com/games/apex-legends/apex-legends/news?type=game-updates`; EA SPORTS FC 27: `https://www.ea.com/games/ea-sports-fc/fc-27/news`; any game: `https://www.ea.com/games/<franchise>/<game>/news` (`?type=`: `news-article`, `game-updates`, `patch-notes`, `guides`, the ones the game has) | EA has no RSS; the news page holds the featured article and the newest 13 (Next.js data). A post is the title, the summary, the image, the date and time, the type as its category and the game's developer as the author. |
| Ubisoft game news (Rainbow Six Siege, The Division 2, …) | Rainbow Six Siege: `https://www.ubisoft.com/en-us/game/rainbow-six/siege/news-updates`; another game: its `…/game/<series>/<game>/news-updates` page, e.g. `https://www.ubisoft.com/en-us/game/the-division/the-division-2/news-updates` | Ubisoft has no RSS; the news page holds its state (`window.__PRELOADED_STATE__`) with the featured article and the newest six. A post is the title, the abstract, the image, the date and time and the site's categories (`game-updates`, `community`, …). |
| NC game boards (AION 2) | AION 2 announcements: `https://api-global-community.plaync.com/aion2_global/board/notice_en/article/search/moreArticle?isVote=true&moreSize=18&moreDirection=BEFORE&previousArticleId=0`; patch notes: the same with `update_en`; other languages: `_de`, `_fr`, `_es`, `_pt` | The AION 2 site is a JavaScript app; its boards read this list. A post is the title, the summary (the list cuts it at 200 characters; with `FullText` the whole notes), the thumbnail, the time and a link to the article on the site. Categories: the tag at the start of the title (`Notice`, `Event`) and the board (`Announcements`, `Updates`). |
| Path of Exile 2: patch notes, news | The pages of its forum: `https://pathofexile2.com/community/patch-notes`, `https://pathofexile2.com/community/announcement` (the news) | Since the full release the patch notes are on the game's own site, no longer in the forum of www.pathofexile.com. The site is a program without a feed; its pages read a list, which XFeeder reads by the tag in the address. A post is the title, the whole text, the time, the author and in news the picture; the time of an event in it is in UTC. The other tags (`discussion`, `feedback`, `support`, `gameplay`, …) and `https://pathofexile2.com/community` are posts of players, many an hour. |
| Minecraft patch notes (Java, Bedrock) | `https://launchercontent.mojang.com/v2/javaPatchNotes.json`, `https://launchercontent.mojang.com/v2/bedrockPatchNotes.json` | The files the launcher reads. A post is the title, the short text (the list cuts it after 255 characters; with `FullText` the whole change list) and the picture; there is no page to link to. Categories: `release` or `snapshot` (Java), `retail` or `beta` (Bedrock), and the version. Only releases: `"Filters": { "Include": ["/^(release\|retail)$/"], "Fields": ["categories"] }`. |
| Bluesky (an account, a custom feed or a list) | An account without replies: `https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor=bsky.app&filter=posts_no_replies` (`actor` = the handle or `did:plc:…`; `filter`: `posts_no_replies`, `posts_with_media`, `posts_and_author_threads`, `posts_with_replies`; `limit` up to 100); a custom feed: `…/app.bsky.feed.getFeed?feed=at://did:plc:…/app.bsky.feed.generator/…`; a list: `…/app.bsky.feed.getListFeed?list=at://did:plc:…/app.bsky.graph.list/…` | Bluesky's public API, no sign-in. A post has no title, so its first line is the title and the rest the text, with links written out; the first image (else the video's or the link card's picture) is the image, and the other images of the post (up to four in all) join it in one Discord gallery (`images`, through `ImageProxy` too), and a link card or a quoted post goes under the text. A repost is its own entry, with the time of the repost and "🔁 who reposted" in the author line. Categories `Repost`, `Reply`, `Quote`, `Pinned`, `Video`, `Sensitive` (a moderation label: no image), for `Filters`. Accounts that asked not to be shown to people who are not signed in (`!no-unauthenticated`) are skipped, and their words are left out of quotes. `https://bsky.app/profile/…` (the profile page and its `/rss`) is read as before. |
| A public Telegram channel | `https://t.me/durov` or `https://t.me/s/durov`; only posts with some words or a hashtag: `https://t.me/s/durov?q=%23tag` | Read from the page Telegram shows to a browser, without an account or a bot: the newest 20 posts or so. The first line is the title; pictures, a video's thumbnail, link cards, files and polls come along, text under a spoiler stays hidden (`▮▮▮`). `Filters` can use the categories `Forwarded`, `Reply`, `Video`, `File`, `Poll` and `Telegram only` (the page does not show what is in the post). Groups, private channels and channels without a preview have no such page; the log says so. |
| NVIDIA drivers (GeForce Game Ready, Studio, Linux x64) | Game Ready: `https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid=120&pfid=929&osID=57&languageCode=1033&isWHQL=1&dch=1&sort1=0&numberOfResults=3`; Studio: the same with `upCRD=1` instead of `isWHQL=1`; Linux: `psid=120&pfid=985&osID=12&languageCode=1033&isWHQL=0&sort1=1&numberOfResults=3` | The service behind NVIDIA's driver pages (there is no driver RSS). `psid`/`pfid` pick a GPU (`120`/`929` = RTX 3080); every current GeForce gets the same driver, so one model is enough. The title is the driver and its version (Linux: the full one, `595.112.13`), the post has the release notes and a download link. Categories: `Game Ready`, `Studio` or `Linux`, the branch (`R620`) and `WHQL`, `Beta`, `Recommended`, `New Feature Branch`. The date is the release day without a time (00:00 UTC), so `MaxAgeHours` under 48 can skip a driver. When nothing matches, the service says so and the feed is empty, not an error. |
| AMD drivers (Radeon Adrenalin, Radeon Software for Linux, chipset) | A product's driver page, e.g. `https://www.amd.com/en/support/downloads/drivers.html/graphics/radeon-rx/radeon-rx-9000-series/amd-radeon-rx-9070-xt.html` or `https://www.amd.com/en/support/downloads/drivers.html/chipsets/am5/x870e.html` (also `previous-drivers.html` pages) | AMD has no driver API or RSS, so XFeeder reads the packages listed on the page: one entry per package and version, with the systems it is listed for as categories (`Windows 11`, `Windows 10`, `Ubuntu`, a Linux distribution) and `WHQL`, `Recommended` or `Optional` from the revision. A Linux release listed once per distribution is one entry. The title carries the version, the link is the release notes (the page itself when a package has none), the post has the revision, the size and AMD's note. The "Auto-Detect and Install" tool has no revision and is skipped. The date is the release day without a time (00:00 UTC). AMD sometimes serves the page without the driver list; that check finds no data and the next one reads it. |
| Unity editor releases | `https://services.api.unity.com/unity/editor/release/v1/releases?limit=5&order=RELEASE_DATE_DESC&stream=LTS` (`stream`: `LTS`, `SUPPORTED`, `BETA`, `ALPHA`, `TECH`) | Unity's release API (the archive page needs JavaScript). One entry per version (`Unity 6000.7.1f1`), linked to its release page, with the stream as a category and `Recommended` when Unity marks it so; the post links the release notes. One release is about 130 KB (the download list), so keep `limit` small. |
| osu! changelog | `https://osu.ppy.sh/home/changelog?stream=lazer` (`stream`: `lazer`, `stable40`, `beta40`, `cuttingedge`, `web`; none for all) | There is no changelog feed. The page carries its builds as JSON, which XFeeder reads (with `Accept: application/json` in `RequestHeaders` the answer is that JSON alone, read the same way). One entry per build (`Lazer 2026.1213.0`), linked to the build's page, with its changes by category (major ones in bold, at most 40) and the categories `Lazer` (the stream) and `Major` when a change is. The news has its own Atom feed: `https://osu.ppy.sh/home/news?format=atom`. |
| AI API changelogs (OpenAI API, Gemini API, xAI API) | `https://developers.openai.com/api/docs/changelog.md`, `https://aistudio.google.com/docs/changelog.md`, `https://docs.x.ai/developers/release-notes.md` | These docs serve their changelogs as Markdown (`.md`), which XFeeder reads: no feed exists. One entry per item, the newest 30: OpenAI per day item of the changelog (the undated cards of "What's new" above it say the same in other words and are left out), titled by its first sentence, with the kind (`Feature`, `Update`, …), the APIs and models as categories; Gemini per bullet of a date section, titled by its bold lead, linked to the date's anchor; xAI per `###` title, without a date (the file has none, so the entry gets the time it was first seen). The items have no ids, so an id is made from the date and the first words (OpenAI), the section id and the title (Gemini) or the title (xAI): rewording those words posts the item again. |
| OpenAI release notes (ChatGPT, models) | `https://help.openai.com/en/articles/6825453-chatgpt-release-notes`, `https://help.openai.com/en/articles/9624314-model-release-notes` | One long help-center article each, without a feed. Each note (an `<h2>` under a day's `<h1>`) is an entry dated by its day, titled by its heading (a day without one: by its first sentence), linked to the article; the newest 30 are read. The id is made from the day and the title, so a renamed note is posted again. Claude's release notes moved from the help center to `https://claude.com/changelog`, which has an RSS feed: `https://claude.com/changelog/rss.xml`. |
| A site's sitemap (e.g. xAI news) | `https://x.ai/sitemap.xml` (any `<urlset>` sitemap; not a sitemap index) | For a site with no feed that keeps a sitemap: one entry per page, linked to it, dated by `lastmod`, titled by a Google News sitemap's title or else as the page calls itself, which takes one request for each new entry (`TidyPosts: false` = the page's name from its address, `grok-4-7` → `Grok 4 7`); the newest 50 by date. With `FullText` and `OgImage` the post has the text and the picture of the page, too. A filter on `link` picks a section: `"Filters": { "Include": ["/\\/news\\/./"], "Fields": ["link"] }` keeps xAI's news. A page whose `lastmod` changes is the same entry (its link is its id). |
| Xbox Game Pass lists (PC) | `https://catalog.gamepass.com/sigls/v2?id=<list>&language=en-us&market=PL` with a list id: `3fdd7f57-7092-4b65-bd40-5a9dac1b2b84` (Recently added), `4165f752-d702-49c8-886b-fb57936f6bae` (Coming to Game Pass), `cc7fc951-d00f-410e-9e02-5e4628e04163` (Leaving soon), `1d33fbb9-b895-4732-a8ca-a55c8b99fa2c` (EA Play Games); `market` is the store region | A list has only product ids, so XFeeder looks their names, pictures, what a game is about and who made it up in Microsoft's catalog, in the language of the address (`language=pl-pl`; without `language` that of the posts, `Settings.Language`), once per product (kept in `gamepass.json` next to the cache; a product the catalog does not name is left out and asked for again a day later). One entry per product, linked to its xbox.com store page, with the list and `Game Pass` as categories, plus `Add-on` for DLC (lists carry add-ons too). The date is when XFeeder first saw the product on that list (the lists have no dates), and the identity is the list and the product: a game that is added and later leaves is two posts. The list ids are what Microsoft's own pages use, not a documented API: if a list's title changes, the log says so. The lists change a few times a week, so `"TimeChecker": 360` is plenty. |
| A site's page | `https://example.com/` or `https://example.com/blog`: XFeeder reads the feed the page names (`<link rel="alternate">`). The page of a category, a tag, an author or a forum's section names the whole site's feed first; there the section's own is read. A page of events leads to its [calendar](calendars.md) and not to the site's blog, unless it led to a feed before. On a page that names none and shows no entries it looks for one: links that look like a feed's address, the site's blog, the usual addresses (`/feed/`, `/rss.xml`, …), at most 14 requests, at most once a week when there is nothing. The feed is remembered and read without the page, which is asked again once a day (`Settings.FindFeeds`). `xfeeder preview <address>` says which feed it is; that address in the config is certain and saves the search. Of 252 sites' front pages 237 lead to a feed. |
| News, a blog, patch notes without a feed | The page itself: `https://www.anthropic.com/news`, `https://arcraiders.com/news`, `https://supercell.com/en/news/` | When the page names no feed and none is found, XFeeder reads the list of links that such a page consists of, found by its form: title, day, picture and first lines of each, without selectors. `#links` behind the address reads them also where the page names a feed (a section of a site whose feed has everything). What was on the page once, is older than a week or comes in at the end of a long page is no news. Pages that were tried, and what to do with one drawn by a script: [pages.md](pages.md). |
| The price of a product, a list of ads, flats, goods or events | The page itself: `https://www.skapiec.pl/site/cat/1/comp/932562482`, `https://www.olx.pl/elektronika/gry-konsole/q-steam-deck/?search%5Border%5D=created_at:desc#max=1500` | For a page without a feed that says for search engines what it shows (schema.org). A product: a post when the price changes, when it is sold out or there again, with the price before and the lowest one since the first check. A list: a post for each new thing, with the price, the place and the picture. After `#`, separated by commas: `max=1500` and `min=200` (only at such a price), `prices` (again when a price on the list changes), `list` (the list of a page about one thing); with one of them also a page that names a feed is read this way. Addresses of shops and sites that were tried, and what to filter by: [prices.md](prices.md). |
| The page of a package, a game or a tag | `https://pypi.org/project/ruff/`, `https://crates.io/crates/tokio`, `https://store.steampowered.com/app/730/`: the address tells the feed, so the feed is read and the page is never asked for. Packages (PyPI, crates.io, RubyGems, NuGet, Packagist), Steam (a game's store page or news, a community group), GitHub (`/releases`, `/tags`, `/commits/<branch>`), GitLab on any site (`/-/releases`, `/-/tags`, `/-/commits/<branch>`, `/-/issues`; gitlab.com, GNOME, KDE, Debian), Stack Overflow and the other Stack Exchange sites (a tag, a question), a tag on dev.to, a list on arXiv, a group on Pepper.pl and its sister sites, a Kickstarter project, Filmweb's news, Royal Road, Webtoons, Letterboxd and MyAnimeList. The page of a podcast on Apple Podcasts and of a musician on SoundCloud has the feed's address in its data. `Settings.FindFeeds: false` = as before. |
| New versions from registries without a feed | Their pages: `https://flathub.org/apps/com.discordapp.Discord`, `https://aur.archlinux.org/packages/yay`, `https://archlinux.org/packages/extra/x86_64/mesa/`, `https://www.npmjs.com/package/vite` (what `npm install` gives, no `beta` or `canary`), `https://addons.mozilla.org/firefox/addon/ublock-origin/`, `https://apps.apple.com/pl/app/discord/id985746746`, `https://open-vsx.org/extension/rust-lang/rust-analyzer`, `https://modrinth.com/mod/sodium`, `https://endoflife.date/linux` (the latest version of every line of some 400 products that is still looked after), and `https://huggingface.co/Qwen`: the new models of an account. Each is one small request to the registry's own API; its address works, too, and there several packages share one: `https://aur.archlinux.org/rpc/v5/info?arg[]=yay&arg[]=paru`, `https://itunes.apple.com/lookup?id=1,2&country=pl`, `https://huggingface.co/api/datasets?author=…`. A post is the name and the version ("mesa 1:26.3.3-1") with what is new, where the registry says it. Categories to filter by: `Rebuild` (Arch and AUR: the same version built again), `Pre-release`, a mod's loader and game version (`fabric`, `26.4`), `LTS`, and `quantized` or `finetune` for models made from another. |
| Android apps: new versions, betas and alphas too | The app's page at Google Play: `https://play.google.com/store/apps/details?id=com.discord`. Discord's alpha, beta and stable: `https://tracker.vendetta.rocks/tracker/index`. Chrome, minutes after a version went out: `https://chromiumdash.appspot.com/releases?platform=Android`. A program's page at Uptodown: `https://instagram.en.uptodown.com/android`. An app in Samsung's store: `https://galaxystore.samsung.com/detail/com.samsung.android.goodlock`. What people put on APKMirror: `https://www.apkmirror.com/feed/`. | Google Play tells the version that everybody gets, the day and what is new (in the language of the posts; `&hl=en` for another), for apps with another version for every device (Chrome, Telegram) only the day; a check is some 200 KB. The versions of testers it shows to an account in the test and to nobody else, so a beta can be followed there when it is an app of its own: `com.chrome.beta`, `org.mozilla.firefox_beta`, `org.mozilla.fenix` (Nightly), `com.microsoft.emmx.canary`, `com.brave.browser_beta`, `com.opera.browser.beta`. Discord's tracker is run by its fans and asks Google Play with accounts in all three channels; it had seven versions 5 to 63 hours before APKMirror. Chrome's list is the project's own, for `Android`, `Windows`, `Mac`, `Linux`, `iOS` and `Webview`, with a link to what changed; `&channel=Beta` gives one channel (a Canary comes twice a day). Uptodown has one version of an app at a time, for some (Instagram) an alpha. The Galaxy Store has Samsung's own apps, many of them nowhere else, and tells the day of a version. APKMirror's feed is a selection of ten: Discord, WhatsApp and Instagram were not in it, and a check every ten minutes missed 1 of 300. Categories to filter by: `Pre-release`, `Alpha`, `Beta`, Chrome's channel and system. |
| Updates of a Steam Workshop item (a mod, a map) | Its page: `https://steamcommunity.com/sharedfiles/filedetails/?id=2009463077`. XFeeder reads the item's change notes, which have no feed: a post per update with what the author wrote, the game's name and the category `Workshop`. An update often has no notes; then the post only says that there is one. |

X (Twitter), Instagram, Facebook, Threads, TikTok, LinkedIn and Spotify have no feeds, and
Reddit ended its own in November 2026. `--check-config`, the dashboard and the test of a feed say so.
An [RSSHub](https://docs.rsshub.app/) of your own reads some of them (`rsshub://`, `Settings.RssHub`).

A complete channel:

```json
"channelsNamed": {
  "cs2": {
    "Webhook": "${DISCORD_WEBHOOK_GAMES}",
    "Thread": "1424422020971499670",
    "RSS": [
      "https://store.steampowered.com/feeds/news/app/730",
      "https://steamdb.info/api/PatchnotesRSS/?appid=730"
    ],
    "TimeChecker": 15,
    "RequestSend": 3,
    "FirstRunSend": 1,
    "Filters": { "Exclude": ["sale", "/\\bdiscount\\b/"] }
  }
}
```

### 2.3 `Filters`: filtering entries

| Setting         | Type             | Default   | What it does |
|-----------------|------------------|-----------|--------------|
| `Include`       | list of patterns | –         | An entry passes when it matches **at least one** pattern. An empty list = everything passes. |
| `Exclude`       | list of patterns | –         | An entry matching any pattern is skipped. |
| `Fields`        | list of fields   | `title`, `contentSnippet`, `categories` | Where to look. Available: `title`, `contentSnippet`, `content`, `categories`, `author`, `link`, `guid`. |
| `CaseSensitive` | `true` / `false` | `false`   | Whether letter case matters. |
| `MaxAgeHours`   | number           | –         | Skips entries older than this many hours. Entries without a date are not dropped. What waits for a digest (`DigestAt`, `QuietHours.Collect`) is as old as it was when it came in. |
| `MaxPrice`      | number           | –         | Skips entries that say they cost more, in their own currency: a deal, a sale, an ad, a flat. What names no price passes. |
| `MinDiscount`   | number, 1–100    | –         | Skips entries that say they are less off, in percent; what is free counts as 100. What names no discount passes. |
| `SkipExpired`   | `true` / `false` | `false`   | Skips an offer that is over before its post: a giveaway or a sale past its end, a deal whose page (`FullText`) says it has expired. Without it such a post says "Ended". |
| `ShowMatch`     | `true` / `false` | `false`   | A post begins with the words of its text around what `Include` found, that in bold: "🔎 Works with laptops, **Steam Deck**, ROG Ally". Not when the title has it. For a channel that watches many feeds for a word (`xfeeder://channels`). |
| `Feeds`         | object           | –         | Further filters for some feeds of the channel: a text from their address and what this table has. An entry has to pass these and the ones around them. |

A pattern is plain text or a regular expression written as `/…/`. In JSON the backslash
must be doubled: `"/\\bv\\d+\\.\\d+/"` means the regex `\bv\d+\.\d+`.
Each field value is checked on its own (the title, the text, every category), so `^` and
`$` anchor to one value: `"/^Build$/"` matches the category `Build`, not `Branch build`.

An object has a pattern, or a list of patterns, for each field that it names, and fits when **all**
of its fields do: `{ "title": ["steam deck", "rog ally"], "author": "/^Valve$/" }` is a title with
one of the two names by the author Valve.

Examples:

```json
"Filters": { "Include": ["patch notes", "update"] }
```
Only entries with "patch notes" or "update" in the title, description or categories.

```json
"Filters": { "Exclude": ["sponsored", "/promotion[s]?/"], "MaxAgeHours": 48 }
```
No sponsored entries or promotions, only from the last 2 days.

```json
"Filters": { "Include": ["/\\bv\\d+\\.\\d+/"], "Fields": ["title"], "CaseSensitive": true }
```
Only entries with a version number (e.g. `v1.2`) in the title.

```json
"Filters": { "Exclude": [{ "categories": "deals", "title": "/iphone|ipad/" }, "sponsored"] }
```
No Apple devices among the deals, but the news of them stay; nothing sponsored.

```json
"Filters": { "MaxPrice": 50, "MinDiscount": 60 }
```
Only what costs up to 50 and is at least 60% off, as far as the entry says so. Pepper, mydealz,
hotukdeals and Dealabs name the price in their feeds, and only on the page of a deal how much less
it is and that it has expired: with `FullText` that page is read before the post, and a deal that
does not fit by then is not posted. A deal that gets cheaper while the feed still lists it is
posted then.

```json
"Filters": {
  "Exclude": ["sponsored"],
  "Feeds": { "pepper.pl": { "MaxPrice": 100 }, "reddit.com": { "Include": ["release"] } }
}
```
Nothing sponsored in the whole channel; from Pepper only what costs up to 100, from Reddit only what
says "release", everything from the other feeds. `Fields` and `CaseSensitive` hold for these filters
too, unless they have their own.

`xfeeder preview --channel Deals` reads the feeds of the channel `Deals` now and says of every entry
whether it passes, and if not, why: `no Include fits`, `left out by Exclude "sponsored"`, `older than
48 h`. Nothing is sent. The page of a feed in the dashboard says the same of its saved entries.
With `--saved` it takes what the worker has saved of these feeds instead of asking them, also of a
channel that follows all others, and lists the newest entries that pass, with the words that were
found: the way to try an alert before it runs.

### 2.4 `Ping`: mentions

Mentions roles, users, `@everyone` or `@here` in a line above the Discord post, so people get a
notification. Telegram posts are not affected.

```json
"Ping": "123456789012345678"
```

The short form pings on every post of the channel: a role ID, or a list of mentions as
Discord writes them, in any mix:

```json
"Ping": ["<@&123456789012345678>", "<@234567890123456789>", "@everyone", "@here"]
```

A bare ID is a role.
The full form limits which posts ping:

```json
"Ping": {
  "Roles": ["123456789012345678"],
  "Users": [],
  "Everyone": false,
  "Feeds": ["/releases"],
  "Include": ["/^v?\\d+\\.\\d+/"],
  "Text": "🔔 New release"
}
```

| Setting | What it does |
|---|---|
| `Roles`, `Users` | Discord IDs (right click → *Copy ID* with Developer Mode on). `<@&ID>` / `<@ID>` also work. |
| `Everyone` | `true` pings `@everyone`. The webhook needs the *Mention @everyone* permission. |
| `Here` | `true` pings `@here` (only members who are online). Same permission as `Everyone`. |
| `Feeds` | Only entries of feeds whose URL contains one of these texts. Empty = all feeds. |
| `Include`, `Exclude` | Only entries matching a pattern, and none matching one, as in [`Filters`](#23-filters-filtering-entries) (`Fields`, `CaseSensitive` work too). |
| `MinDiscount`, `MaxPrice` | Only an entry that says it is at least so many percent off, or costs at most so much (what is free is 100 % off). Unlike in `Filters`, one that names no discount or price does not ping. |
| `Text` | Text before the mentions. |

A list of such objects pings different people for different things in one channel, each rule on
its own. An entry that fits two rules mentions both, and a bare ID in the list is for every post:

```json
"Ping": [
  { "Roles": ["123456789012345678"], "Include": ["epic"], "Text": "🎁" },
  { "Roles": ["234567890123456789"], "MinDiscount": 90, "Text": "🔥" },
  { "Users": ["345678901234567890"], "Feeds": ["gog.com"], "MaxPrice": 20 }
]
```

A rule with a mistake (a pattern that cannot be read, 120 %) is left out and named at the start and by
`--check-config`: without what it waits for it would ping for every post.

A role is pinged only when it is *mentionable* (Server settings → Roles) or the webhook may
mention everyone. A digest (`DigestAt`, `DigestFrom`,
`QuietHours.Digest`) mentions by each rule once when one of its entries would, however many messages it takes.
Only the mentions set here notify anyone: `@everyone`, `<@&…>` or
`<@…>` written in a feed entry are shown as text and never ping. Edits (`xfeeder rerender`,
`SteamMerge`) never ping again. `--dry-run` shows `(ping …)` next to entries that would ping.

Steam builds (`steampics://`) have the kind of change as their first category: `Build`
(new public build), `Branch build`, `Branch added`, `Branch removed`, `Changelist`. To ping
only for a new public build of Counter-Strike 2:

```json
"Ping": {
  "Roles": ["123456789012345678"],
  "Feeds": ["steampics://730"],
  "Include": ["/^Build$/"],
  "Fields": ["categories"],
  "CaseSensitive": true
}
```

`Feeds` compares text, so `steampics://730` would also match `steampics://7300`; list such
feeds in another channel or use `Include` to tell them apart.

### 2.5 Slack, Mattermost and a JSON webhook

A channel can post its feed entries to these besides (or instead of) Discord and Telegram.
Each one has its own history: one that is added to an existing channel marks what is already
there as seen (as on the first check, `FirstRunSend` counts) and sends only new entries. The
channel's history key does not change. Messages read from a Discord channel (section 6) are not
passed on to them.

| Setting | Value | What it does |
|---|---|---|
| `Slack` | `"https://hooks.slack.com/services/…"` or `{ "Webhook", "Username", "IconUrl" }` | One attachment per entry: the title linked to the article, the summary, what is offered and until when, the image, the author, the feed and the time. |
| `Mattermost` | `"https://chat.example.com/hooks/…"` or `{ "Webhook", "Username", "IconUrl" }` | The same message; Mattermost reads Slack's attachment format. |
| `JsonWebhook` | `"https://…"` or `{ "Webhook", "Body", "Headers" }` | The entry as JSON, for n8n, Home Assistant or your own script. Any 2xx answer is a delivery. With a `Body` that JSON goes out instead, for services that want one of their own kind (below). |

```json
"games": {
  "RSS": ["https://example.com/feed"],
  "Slack": "${SLACK_WEBHOOK}",
  "Mattermost": { "Webhook": "${MATTERMOST_WEBHOOK}", "Username": "XFeeder" },
  "JsonWebhook": "${N8N_WEBHOOK}"
}
```

What `JsonWebhook` sends:

```json
{ "title": "…", "link": "https://…", "date": "2026-12-18T10:00:00.000Z", "author": "…",
  "subject": "…", "summary": "…", "image": "https://…", "categories": ["…"],
  "feed": "https://example.com/feed", "channel": "games",
  "offer": { "status": "Free now", "until": "2026-12-26T16:00:00.000Z", "price": "63 zł" } }
```

(`offer` only for a free game, a discount, a release, an event and the like.)

**A `Body` of your own** reaches services that take JSON of their own kind: a notification on your
phone, a chat at work. Its texts may hold `{title}`, `{text}` (the summary), `{offer}` ("🎁 Free now ·
until 2026-12-26 17:00 · instead of 63 zł", by the clock of the machine), `{link}`, `{author}`,
`{site}`, `{subject}`, `{date}`, `{image}`, `{categories}`, `{feed}` and `{channel}`. What an entry
does not have is left out with its key; `"{categories}"` alone is a list. `Headers` go along, for
example a token, whole from `.env` (`NTFY_AUTH=Bearer tk_…`).

```json
"games": {
  "RSS": ["https://example.com/feed"],
  "JsonWebhook": {
    "Webhook": "https://ntfy.sh/",
    "Body": { "topic": "my-games-8f3k", "title": "{title}", "message": "{offer}\n{text}", "click": "{link}", "attach": "{image}" }
  }
}
```

| Service | `Webhook` | `Body` |
|---|---|---|
| [ntfy](https://docs.ntfy.sh/publish/), notifications on a phone or computer | `https://ntfy.sh/` or your own server, without the topic; `"Headers": { "Authorization": "${NTFY_AUTH}" }` when it needs one | above; `"priority": 1` to `5` |
| [Gotify](https://gotify.net/docs/pushmsg), the same on your own server | `https://gotify.example/message` with `"Headers": { "X-Gotify-Key": "${GOTIFY_TOKEN}" }` | `{ "title": "{title}", "message": "{text}", "priority": 5, "extras": { "client::notification": { "click": { "url": "{link}" }, "bigImageUrl": "{image}" } } }` |
| Microsoft Teams, a workflow that posts what a webhook gets | the workflow's address | `{ "type": "message", "attachments": [{ "contentType": "application/vnd.microsoft.card.adaptive", "content": { "type": "AdaptiveCard", "version": "1.4", "body": [{ "type": "TextBlock", "weight": "Bolder", "wrap": true, "text": "[{title}]({link})" }, { "type": "TextBlock", "wrap": true, "text": "{text}" }] } }] }` |
| Google Chat, Rocket.Chat and others that take a `text` | the webhook's address | `{ "text": "{title}\n{text}\n{link}" }` |

(ntfy, Gotify and Teams as their documentation has them in December 2026; tried with a server that
shows what comes, not with the services.)

- Keep the webhook addresses in `.env`: the address is the password. Logs and diagnostics hide
  the secret part (Slack's path, Mattermost's `/hooks/<id>`, `/webhook/…` of n8n and Home
  Assistant) and the dashboard shows only the host.
- Neither Slack nor Mattermost has Discord's `allowed_mentions`, so feed text cannot ping
  anyone: a zero-width space goes after an `@` that starts a word (`@all`, `@channel`,
  `@here`, `@name`) and inside Slack's `<!channel>` and `<@U…>`. The text looks the same. In a
  `Body` of `JsonWebhook`, too, and inside Google Chat's `<users/all>`.
  Slack text is also sent with `&`, `<` and `>` as entities, as Slack asks; Mattermost text as
  written.
- `Username` and `IconUrl` change the sender's name and picture. Slack app webhooks ignore
  them; Mattermost uses them only when its "Enable integrations to override usernames /
  profile picture icons" settings are on.
- A webhook that is gone (HTTP 403/404/410, Slack's `no_service`, `channel_not_found`,
  `channel_is_archived`, `action_prohibited`, Mattermost's invalid or disabled hook) is
  skipped for the rest of the check, and its entries are tried again on the next check. On
  HTTP 429 XFeeder waits as long as `Retry-After` says, up to 30 s and twice; when it asks for
  more, the entries wait for a later check.
- `Ping` mentions are Discord only.

### 2.6 `Replace`: what a site writes into every post

A score, a "read more", the name of the site behind every title: what you do not want to read in
each post goes, or gets other words.

```json
"Replace": [
  "Read the full article on Example News",
  { "Find": "/^Thumb Score: .*$/", "In": "text" },
  { "Find": "/^(.+) \\| Example News$/", "With": "$1", "In": "title" },
  { "Find": "Giveaway", "With": "Free game" }
]
```

| Key | Type | Default | What it does |
|-----|------|---------|--------------|
| `Find` | text or `/…/` | required | What to look for: a text, letter by letter, or a regular expression. `^` and `$` are the beginning and the end of a line, and `(?i)` at its start ignores upper and lower case. A text alone in the list is a `Find` to take out. |
| `With` | text | `""` | What comes in its place; with an expression `$1` is its first group. Empty: it goes, and with it a line that has nothing else. |
| `In` | `"title"` / `"text"` | both | Only in the title, or only in the text. |

- The rules are applied one after another to posts, digests and templates of every destination, and
  `Ping` goes by the words of the post. `Filters`, the history and the comparison with the other
  feeds of the channel see what the site wrote, so a new rule posts nothing again.
- In the text a link is `[name](address)` and bold is `**…**`, which an expression has to allow for.
- A title of which nothing would be left stays.
- `xfeeder preview --channel Deals` shows the titles as the rules leave them, and names under each
  entry what they found.

## 3. `ChannelDefaults`: shared channel settings

Settings written in `ChannelDefaults` (formerly `DefaultChannel`) go to every channel.
What the channel itself says takes precedence. The `Telegram` and `Discord` objects are
merged field by field.

```json
"ChannelDefaults": {
  "Webhook": "${DISCORD_WEBHOOK}",
  "TimeChecker": 30,
  "RequestSend": 5,
  "Filters": { "Exclude": ["sponsored"] }
},
"channels": [
  { "RSS": ["https://a.example/feed"] },
  { "RSS": ["https://b.example/feed"], "TimeChecker": 10 }
]
```

Both channels post to the same webhook. The first is checked every 30 minutes, the second
every 10.

## 4. `Settings`: general settings

| Setting                 | Type             | Default   | What it does |
|-------------------------|------------------|-----------|--------------|
| `Logs`                  | `true` / `false` | `false`   | Also writes ordinary information to the log (stdout / `journalctl`), e.g. every send. Warnings and errors are always written. |
| `DebugExpert`           | `true` / `false` | `false`   | Detailed technical events (`[Expert] {...}`) in the log. For hunting bugs; a lot of text. |
| `MaxConcurrentChannels` | number 1–8       | `1`       | How many channels can be checked at once. A channel that takes long does not count (`OvertakeSlow`); with `2` one does not hold up the rest from the start (e.g. a site through the browser). |
| `MaxConcurrentFeeds` | number 1–16 | `4` | How many feeds of one channel are read at once. New entries still go out one feed at a time and in the order of the list; only a feed that takes longer than 3 seconds is overtaken by the ones behind it, so a server that does not answer no longer holds up the channel. Feeds of one site (`blog.example.com` and `example.com`) are read one after another, so nothing changes for the site, and a channel starts one browser at a time. Costs about 6 MB of memory while a channel with large feeds is checked, nothing between checks. `1` = one after another, as before. |
| `AdaptivePolling` | `false` / `true` / object | `false` | A separate interval for each feed, computed from the dates of its entries. After a fresh entry (younger than `BurstHours`, default 6) the feed is checked every `MinMinutes` (5); otherwise every average gap between the latest entries / `Divisor` (8). Always between `MinMinutes` and the channel's `TimeChecker`, so **no feed is checked less often than without this option** (a game updated once in six months stays at `TimeChecker`). Example: `{ "MinMinutes": 5, "BurstHours": 6, "Divisor": 8 }`. A channel (or `ChannelDefaults`) can have its own object or `"AdaptivePolling": false`. `false` = the previous scheduler. `xfeeder preview <URL>` shows which interval a feed would get. |
| `RoundTimes` | `true` / `false` | `true` | Many sites plan their articles for 6:00 or 14:30: of 7,695 entries of 438 feeds 24% had the time of a full or half hour. When half of a feed's newest entries have, its checks fall right behind those times (45 to 65 seconds later) and keep their number: every 30 minutes at 14:00:50 and 14:30:50, not at 14:20 and 14:50. With `AdaptivePolling` for each feed, else for a channel that has such a feed. `false` = as before. |
| `OvertakeSlow` | `true` / `false` | `true` | What waits for a slow site holds up nobody else. A channel whose check takes longer than ten seconds no longer counts for `MaxConcurrentChannels`: the next ones are checked meanwhile, with at most three slow ones at a time (a `Solver` still gets no more pages at once than `MaxConcurrentChannels` says). And a site (`host:port`) that has failed twice in a row through all three attempts (HTTP 500 to 504, no answer, no connection) gets one attempt for each further address until it answers again. With 20 feeds of a site that takes requests and never answers, all other channels waited until each of them had failed, 46 seconds each. Within a channel a feed that waits for the turn of its site takes none of the places of `MaxConcurrentFeeds`: behind five such feeds the others were read after 93 seconds, and now at once. `false` = as before. |
| `ShareFeeds` | `true` / `false` | `true` | A feed that stands in several channels is asked once: what the check of one channel has read in the last two minutes (at most a quarter of `TimeChecker`) does for the others too, and one that comes while another is still asking waits for that answer. A channel that only collects (`DigestAt`, `QuietHours.Collect`) makes do with half of its `TimeChecker`. When one channel finds something new, the others with that feed look at once, with `AdaptivePolling`. "Check now" in the dashboard always asks. `false` = each channel asks for itself, as before. |
| `SteamMerge` | `false` / `true` / object | `false` | One post per game update. Whatever comes first (a SteamDB build or a Steam announcement) is posted right away. When the other one arrives within `WindowHours` (12) for the same game in the same channel, the first post is **edited**: the announcement's title, notes and picture plus a build line and a SteamDB button. Every build without an announcement stays its own post; an announcement joins the newest build that does not have one yet. Only announcements that look like an update join (update, patch, hotfix, version… or a title already named by SteamDB), so events and sales stay separate. When the edit fails, the entry is posted normally; when Discord does not say whether it was made, the same edit is tried again at the next check. Example: `{ "WindowHours": 12 }`. `false` = every entry separately, as before. Needs `sent.json`, so it works for posts sent since the version with `xfeeder rerender`. |
| `PostText` | `true` / `false` / object | `{ "Length": 1500 }` | Discord post text for RSS, Atom and Steam events: up to `Length` characters (300–3500) of the entry, cut at the end of a line (only what is seen counts, not the addresses of links; with them a text has at most 3500), with headings in bold, links with their own text as `[text](url)` and a line that is only a Steam store or YouTube URL as a short named link. `false` (or `"Enabled": false`) = the previous text: the first ~500 characters, at most 800, plain. Telegram and delivery history are not affected. Discord takes at most 10 KB per message, addresses of pictures included, so a text in Chinese, Japanese or Korean ends at about 3000 characters. |
| `SkipUnchangedBody` | `true` / `false` | `true` | A feed that answers 200 with the entries its saved ones were parsed from (same config) reuses those, like after a 304, instead of parsing again; the answer's `ETag`/`Last-Modified` are still saved. What no entry is made of may differ: when the feed was generated, an RSS channel's own title and dates, comment, view and vote counts (WordPress, YouTube, Steam), Steam's image host. A web page has to be the same byte for byte. A feed that has nothing left to send is then not compared with the history either, until its entries, the config or the history change. The key of the body is saved with the entries (`bodyKey` in the feed store), so a restart reuses them too; only for the same XFeeder build and config, so after an update or a config change each feed is parsed once. Not for the free-game APIs, whose entries also depend on the time; with `Diagnostics` on every entry is compared at every check. `false` = always parse and compare. |
| `MovedEntries` | `true` / `false` | `true` | An entry is known by its address, so a site that changes the addresses in its feed (https, a new domain, other permalinks, one corrected slug) used to get its whole feed posted again. An entry at an address the feed did not list before now counts as one that is gone from it when both have the same title and date and the same text (without a text: the same end of the address), or when their addresses differ only in `http`/`https`, `www.`, a slash at the end, encoding, order of the query or tracking and title or date are the same, or when guid, title and date all are. In a list that lost all its dates, or has some for the first time (the site writes them in another way), the same title and text are enough. The new address is added to the history, nothing is posted, the log says how many. Compared is the last list the feed gave (`cache.feeds.json`); in one of fewer than three entries only the guid counts. `false` = as before: such entries are posted. |
| `SkipOldEntries` | `true` / `false` | `true` | When a feed gets longer (its site raises the limit from 10 to 100, imports an archive, a planet adds a blog), the entries behind its old end look new, and all of them used to be posted. When at least three entries come in that are older than everything in the feed's last list, and the list got longer by at least three, they are recorded as seen; the log says how many. The same goes for an old version of the whole feed, which a cache in front of a site gives now and then, and for an entry older than a week that takes the place of a deleted one, both only in feeds with the newest entries first. Newer entries are posted as always, and so are one or two with an old date that make the list longer. Not for YouTube playlists that somebody puts together (`PL…`) and the stores' free games. `false` = post them, as before. |
| `OncePerChannel` | `true` / `false` | `true` | An entry that two feeds of a channel have is posted once: a site's feed and its section's, a deal in "hot" and in its group, a commit on two branches, a planet and the blog it collects. It is the same entry when the address is the same and the titles are too (a feed may add its own name to them); a free game is the same when the store and the game's name are (Epic, Steam and GOG next to GamerPower, for 30 days); one that a filter hid in one feed can still come from the other. The newest 2,000 posts since the start are known, 100 of them after a restart, too (`cache.json`), and for Discord 2,000 (`sent.json`). A digest lists it once, too. Two channels each post it. `false` = once per feed, as before. |
| `GiveawayStarts` | `true` / `false` | `true` | A free game (Epic) or a free weekend (Steam) that was posted before it began, as `Upcoming`, is posted again when it begins: with "🎁 Free now · until …" and the button to claim it. Of a channel's two sources (Epic and GamerPower) the first one that has it posts it. A game that was free before the update of XFeeder is not posted late. `false` = one post, before it begins, as before. |
| `OnTime` | `true` / `false` | `true` | Where a source says when something begins, XFeeder looks at it in that second and not at the next check of the channel: a game that Epic gives away next, a free weekend, a sale or a fest on Steam, a game of your wishlist or of a studio that comes out. The post comes a second after the beginning; in December 2026 two games of Epic's came five and a half and almost seven minutes after it. A mystery game that has no name yet is asked for every minute until it has one, for up to half an hour, and a game that is not out on time every five minutes. `false` = at the next check, as before. |
| `GiveawayEnds` | hours, up to `168` | absent | A reminder: so many hours before its end a free game is posted once more, as "⏰ Last hours · until …", for those who forgot. `3`: three hours before. Once for each game, also when two sources of a channel have it, and not for a game that is found in its last hours. The post has the category `Last hours` next to its own, for `Filters` and `Ping`. For what is free to keep, of Epic, GOG, Steam and GamerPower, where the end is known. |
| `RepostGuard` | `false` / `true` / object | `false` | A second protection against a known feed whose links or ids change all at once, for what `MovedEntries` does not know again: on 25.11.2026 Mesa's release links moved to another host and its 494 old releases were posted again. When at least `MinEntries` entries, and at least `Share` % of what the feed lists, are pending at once, the pending entries dated more than `MaxAgeHours` ago are recorded as seen instead of posted, with a warning in the log. `true` = `{ "MinEntries": 10, "Share": 80, "MaxAgeHours": 48 }`; `"Enabled": false` turns an object off. Undated entries are always posted (they carry the time of the check). After a downtime longer than `MaxAgeHours`, the older entries of a busy feed are skipped as well. |
| `DiscordPacing` | `true` / `false` | `true` | Webhook posts are paced by Discord's rate-limit headers: while the webhook's bucket has requests left, the next post goes at once; when it is empty, XFeeder waits `X-RateLimit-Reset-After`; posts of other channels through the same webhook that are still on their way count, too; an answer without these headers keeps the old 500 ms gap. Discord also takes only about 30 posts a minute into one channel, from all webhooks together, which it says only by refusing one: from then on posts to that webhook wait for their place, one every 2 s after a burst of 30, and none is given up for it. `false` = a fixed 500 ms pause after every Discord post, as before. Telegram keeps its 500 ms pause either way. |
| `RetryUnconfirmed` | `true` / `false` | `false` | What happens to a post that was sent but never answered (no answer within a minute, a connection that broke off, a gateway's 504): nobody can tell whether it is there. By default it counts as sent, so it never comes twice; the error log names it, and *Forget* in the dashboard's delivery history sends it again. That destination gets nothing more in the same check, so while it does not answer at most one entry a check can be lost and the rest wait. `true` = post it again at the next check, as up to 3.1: never lost, but it can be there twice. A post that certainly did not arrive (no connection, an error status) is always tried again. |
| `SendJournal` | `true` / `false` | `true` | Before a post goes out, the entry and its destination are written to `cache.sending.json`, a small file next to `cache.json`. When XFeeder ends in the middle of a post (killed, no power, a full disk), the next start finds it there and treats it like a post nobody confirmed (`RetryUnconfirmed`): by default kept as sent, named in the error log. When the file cannot be written, nothing is posted until it can. `false` = no note, as up to 3.1: such an entry is posted again, and with a full disk once at every start. Costs about 0.2 ms of CPU a post. |
| `SkipCrashingFeeds` | `true` / `false` | `true` | An error in XFeeder itself that a feed causes (a "panic" in the log) ends the program. Started again by systemd or Docker, it would read the same feed and end again, and no other feed would be posted. So the feed's address is written to `cache.stopped.json`, the log names it, and the next start leaves that feed alone for 6 hours, then 12, then a day; its page in the dashboard says "Paused; asked again in …" and can end the pause. Please report such a feed. Read at start. `false` = as before. |
| `SkipUnchangedTelemetry` | `true` / `false` | `true` | The worker writes as little as it can to its two dashboard files. `config.json.activity-runtime.json`, the last 2,000 events (300 KB), is written once a minute (or after 500 new events); what came after it is in the small `config.json.network-runtime.json`, written every 2 s when something changed and every 4 s when nothing did. The dashboard reads both and is as fresh as before. `false` = both whole every 2 s, as before. |
| `CompactHistory` | `true` / `false` | `true` | The delivery history (`cache.json`: the ids already sent, up to 2,000 per feed and target) is kept in memory as one compact text per feed instead of a tree of JSON values, about half the memory (12 MB less for 206,000 ids); a feed's ids are unpacked only while that feed is processed. `cache.json` is written exactly as before. Read at start. `false` = keep the tree, as before. |
| `PackedLoad` | `true` / `false` | `true` | With `CompactHistory`, the history is packed while `cache.json` is read instead of after: the ids never exist as a tree of JSON values, so the start needs less memory (102 feeds with 2,000 ids each: peak 57.2 -> 39.5 MB on the static build). Same data in memory, `cache.json` unchanged. Read at start. `false` = read the file first, then pack, as before. |
| `CompactFeeds` | `true` / `false` | `true` | The feeds' saved entries (`cache.feeds.json`) are nearly always unread: they are what a feed that has not changed still lists. The running worker keeps them deflated, about a third of their size, and unpacks a feed's only when they are needed (0.14 ms). 500 feeds with 25 MB of entries: 57 -> 34 MB of memory. The file stays plain JSON. `--once` keeps them as text either way. Read at start. `false` = keep the text, as before. |
| `FeedsSaveMinutes` | `1` to `60` | by size | How often at most the feeds' state (`cache.feeds.json`) is written to the disk. It is rewritten whole, so by default a large file waits longer: a minute per megabyte, at most 15 for new entries and 3 for a feed that fails or is back; after "Check now" and "Fetch again" in the dashboard at once. A crash in between costs downloads, never a post (`cache.json` is written after every post); a normal stop writes it. `1` = every minute, as before. |
| `QuickRecovery` | `true` / `false` | `true` | A feed that fails for some hours and comes back is noticed sooner. Failures pause a feed (from the 3rd in a row the wait doubles, up to 6 h); with this the wait is also at most a quarter of how long the feed has been failing, and at least 30 min. A feed that is back ends the pauses of the other feeds of its host that began to fail with it. Made for YouTube, whose feeds answer 404 or 500 for hours at night. `false` = the doubling wait alone, as up to 3.1. |
| `DisableAfterFailures` | number ≥ 1 | absent | After this many failed checks in a row a feed is disabled: it is no longer fetched until **Fetch again** on its dashboard page (the log and the dashboard say when). Failures already pause a feed (`QuickRecovery`); this stops it. YouTube's feeds fail for hours at night, so with them use 20 or more. Absent or `0` = never disable, as before; a feed disabled earlier is then fetched again and its next success clears the mark. |
| `PostVideos` | `true` / `false` | `true` | The video of an entry plays in its Discord post, where its still would be: a Bluesky or Mastodon video, a `<video>` in an entry without a picture of its own (or whose picture is the video's still), an enclosure of type `video/…` up to 250 MB. Discord loads MP4, WebM and MOV by address (tried up to 249 MB), not HLS. An article with a picture keeps it, and its videos are links in the text (`TidyPosts`). When a site does not let Discord have a video, the still takes its place a few seconds after the post (`DropBrokenImages`). Telegram, Slack and Mattermost get the still, as before. The sound file of an entry (an episode of a podcast, an article read aloud) gets a button of its own, "Listen (52 min)", and on Telegram a link; with `AudioPlayer` of the channel it plays in the post. `false` = the still everywhere. |
| `HideAdultPictures` | `true` / `false` | `true` | Pictures and videos that a feed marks as not for everybody (`<media:rating>adult</…>`: Mastodon when the author calls a post sensitive, mature works on DeviantArt, PeerTube) go out blurred, and a press shows them: the spoilers of Discord and Telegram. Slack and Mattermost have none, so there the post goes out without the picture, and `JsonWebhook` gets `"adult": true`. Such an entry has the category `Sensitive`, as posts of Bluesky with a label have (whose pictures are left out), so `"Exclude": ["Sensitive"]` with `"Fields": ["categories"]` in `Filters` leaves it out altogether. `false` = shown like any other. |
| `DropBrokenImages` | `true` / `false` | `true` | Discord loads the pictures of a post itself, and some sites refuse it (blender.org, amd.com). XFeeder asks Discord a few seconds after a post, or after an edit, which pictures it has, and takes those it could not load out of the post; the post is then marked as edited. The log names each such site once. `false` = such a picture stays as an empty frame, as before. |
| `ImageProxy` | URL prefix | absent | A post's image is loaded through this relay, for sites whose images Discord or Telegram cannot load (hotlink protection). With `{url}` in the prefix the image address goes there, percent-encoded (`https://images.weserv.nl/?url={url}`); without, it is appended as it is (`https://relay.example.com/`, as rsstt-img-relay takes it). Only the address in the post changes: Discord or Telegram ask the relay, XFeeder does not. A channel can set its own `ImageProxy` or `false`. Absent = images as they are. |
| `ImageProxyHosts` | list of hosts | all | Only images from these hosts (and their subdomains) go through `ImageProxy`, e.g. `["cdn.example.com"]`. A channel can set its own list. |
| `RssHub` | URL | absent | Your [RSSHub](https://docs.rsshub.app/) instance, e.g. `https://rsshub.example.com`: feeds written as `rsshub://<route>` (`rsshub://github/issue/DIYgod/RSSHub`, as RSSHub Radar and Follow copy them) are fetched from `<RssHub>/<route>`. The feed keeps its `rsshub://` address for its history, so a new instance posts nothing again. No default: the public rsshub.app answers bots with a Cloudflare challenge. Without it an `rsshub://` feed fails with a message. An instance that needs an access key is not supported. |
| `ParagraphGaps` | `true` / `false` | `true` | An empty line between the paragraphs of an article in a post on Discord, and in Telegram's `LongPosts`. A paragraph is a line of 100 characters or more; list items, a heading and its text, short lines such as the notes of a patch, quotes and code stay together. `false` = one right under the other, as before. |
| `TidyPosts` | `true` / `false` | `true` | Post texts without what only leads around the article or back to it: last lines like "The post X first appeared on Y" in any language, "[Read full story](…)" and "[Comments](…)"; first lines with the post's own address, only its date, its author or how long it takes to read; links with nothing to read (a picture that leads to its large version, a share button); a heading's `¶`, footnote numbers and "Your browser does not support the video tag"; menus, buttons and the letters of drawings (`<nav>`, `<button>`, `<svg>`); lines that are only buttons and tools of a page ("[Subscribe now](…)", "[Share](…)", "[History](…) ⋅ [Edit](…)", the same text in other languages) or the way to another article ("Read also: [Another one](…)"); captions of pictures (not of quotes and tables, and not when they are most of the post); a last line of tags; a first or last sentence that the site has in a third of its posts or more ("Welcome to our newsletter …", "This text was first shown on …", links to its accounts). An embedded YouTube or Vimeo player and the post's own videos and sounds (`<video>`, `<audio>`) become a line with a link, "[…]" at the end "…", a link through Steam's "you are leaving" page a direct one, an address loses what only counts its visits (`fbclid`, the `utm_source` of a newsletter; not the marks by which an author earns) and the look of a button of Steam (`style=button`), one longer than 50 characters inside a line shows its site and last part, and what hnrss.org says about a post is one line, `▲ 205 · [💬 125](…)`, which stays above an article's text. Six or more list items of a few words share a line ("Deadpool · Venom · Morbius"), a table of up to eight short columns has a line per row, and the lines of a commit message or a mail that are wrapped at 72 characters are paragraphs. A link of more than 45 characters in the middle of a sentence is on its first words (Discord on a computer does not part a link: it began a line of its own), and a number does not break after its thousands. Lines typed with "- " are a list like all others, a line in brackets above a text ("[ MAPS ]") is a heading, sentences that a site ran into each other begin a line again, powers and indexes are small characters (10⁶, CO₂), and the smileys of the Pepper sites are emoji ("(y)" is 👍). Names and commands that an article sets as code (`<code>`) are code in the post. A shortened text does not stop at a line that only announces what follows ("This update includes:"), nor in the middle of an HTML tag, and shows no `[` of a link whose address was cut off. A post that is only a picture gets the text its author gave the picture (xkcd). The post of a YouTube video says whose video it is and when it came out, and shows its title as it is written. A date without an hour (the feed only knows the day) is shown without one. A line that says more than that, leads elsewhere or is the only one stays. `false` = the texts as before. |
| `PostSubject` | `true` / `false` | `true` | A post says what it is about where its title does not: the game of a Steam post (`👾 ARC Raiders`, instead of `🌐 store.steampowered.com`), the repository of a commit or a release (`📦 yhymid/XFeeder`, next to the author; a commit with the branch whose feed it came from: `📦 yhymid/XFeeder · Beta`), the registry of a new version (`📦 Flathub`). Steam's feeds have only the game's number; its name is asked for once, before the first post about the game (`store.steampowered.com`, 3 KB, at most 5 s), and never in a dry run. Also in digests, on Telegram, Slack and Mattermost, for `JsonWebhook` (`subject`) and in templates (`{subject}`). `false` = as before. |
| `Language` | `"en"` / `"pl"` | `"en"` | The language of XFeeder's own words in posts: "Open", "Claim", "Listen", "Free now", "until", "Out now", "12 new posts", the titles of the lists of Steam. `"pl"` = Otwórz, Odbierz, Posłuchaj, Za darmo, do, Już dostępne, 12 nowych postów. What comes from a feed stays in its language. Steam and Game Pass are asked for their names and texts in Polish, too ("Wiedźmin 4"), unless the address names a language (`l=english`, `language=en-us`), and the page of a game in `RSS` leads to its news in Polish. The categories stay English (`Filters` and `Ping` go by them), as do the posts on builds and changelists, which have the words of SteamDB. Discord shows times in the language of each reader. |
| `SteamLanguage` | Steam's name of a language: `"polish"`, `"german"`, `"french"`, `"spanish"`, `"brazilian"`, … | none | Everything from Steam in this language, where an address does not name one (`l=…`): names and texts of games as with `Language`, and the news of games and groups by their feeds' own addresses. Studios translate their news themselves: of 203 games 49 had some of their ten newest in Polish and 25 at least half of them, among them all of Counter-Strike 2, Dota 2, Deadlock, Team Fortress 2 and GTA V and nearly all of Cyberpunk 2077; the others stay English. The entries are the same ones, with the same links and dates, so nothing is posted again when it is switched on or off. `Filters` on titles then see the translated title ("Aktualizacja", not "Update"). Not for Steam's news of all games (`/feeds/news/`), which are others in each language. |
| `UpdateBranch` | `"Main"` / `"Beta"` | `"Main"` | Where the page **Update** of the dashboard and `xfeeder update` take new versions from: the finished releases, or the newest code, compiled on the server ([deployment.md](deployment.md#updating)). Nothing is updated without the button or the command. |
| `ForumPosts` | `true` / `false` | `true` | A webhook of a forum or media channel opens a thread with every post, and Discord refuses one without a name (`220001`). XFeeder sends it again with the entry's title as the name, at most 100 characters, and that webhook's next posts at once; after a restart it is asked once more. The tags are the channel's `ForumTags`. Later edits (`SteamMerge`, `DropBrokenImages`, `xfeeder rerender`) find the post in its thread. With a `Thread` in the channel everything goes there, as before. `false` = such posts are refused, as before. |
| `HonestUserAgent` | `true` / `false` | `true` | XFeeder asks under a browser's name (`Chrome/120`). A site that refuses it (HTTP 403, 405, 406, 418, 520) is asked once more under XFeeder's own, `XFeeder/3.1.0 (+https://github.com/yhymid/XFeeder)`, and gets that name from then on when it answers (until a restart). One that refuses both is asked twice again after a day. A `User-Agent` in `RequestHeaders` is kept. `false` = refused is refused, as before. To use the own name everywhere: `"RequestHeaders": { "https://": { "User-Agent": "XFeeder/3.1 (+https://github.com/yhymid/XFeeder)" } }` (only amd.com, of 290 sites, refuses it). |
| `RequestHeaders` | object: URL prefix → `{ "User-Agent": "…", "Accept": "…", "Accept-Language": "…" }` | none | Headers for the URLs that start with a prefix, when a site answers differently than to XFeeder's defaults (a browser User-Agent and an RSS-first Accept): osu!'s changelog gives JSON only for `Accept: application/json`, some sites refuse a browser User-Agent without a browser behind it. Example: `"RequestHeaders": { "https://osu.ppy.sh/home/changelog": { "Accept": "application/json" } }`. The longest matching prefix wins (profiles are not merged). Only these three headers: no cookies or credentials, which are ignored with a config warning, as are empty values and values with line breaks. Applies to plain downloads (not the GitHub API, a browser fallback or a cleared session). Without the setting nothing changes. |
| `HtmlLists` | object: URL prefix → `{ "itemSelector": "…", "titleSelector": "…", "linkSelector": "…", "dateSelector": "…", "imageSelector": "…", "contentSelector": "…", "maxItems": 100 }` | none | A page without a feed read as a list of cards with CSS selectors, for the URLs that start with a prefix (the longest matching prefix wins). Every element `itemSelector` finds (required) is one entry: the title is the text of the first `titleSelector` match (default `h1, h2, h3, h4, .title`; a card without one is skipped), the link the `href` of the first `linkSelector` match (default `a[href]`) or of the card itself when the card is a link, the date the `datetime` attribute or the text of the first `dateSelector` match, else its `data-date` attribute (default `time`; also written out, `16 grudnia 2026`, `Dec 16, 2026 2:30 pm`, `16.12.2026 14:30`, in English, Polish, German, French, Spanish, Italian and Portuguese; without a zone it is UTC; an unreadable or missing date, also `05/06/2026`, which may be May or June: the time of the check), the picture the first `imageSelector` match (default `img`: `src`, `data-src` or the first `srcset` address), and the post text the HTML of the first `contentSelector` match (none unless set). At most `maxItems` (1–100, default 100) per page. The link is the entry's identity, so a card that changes its text or moves is not posted again. Example: `"HtmlLists": { "https://example.com/news": { "itemSelector": "article.news-card", "titleSelector": "h3", "dateSelector": "time" } }`. Only HTML answers to plain downloads; a page whose selectors find nothing goes on to the other parsers (with a log warning). Bad selectors and unknown keys give config warnings. Pages that come through Scrapling use `htmlParseOptions` (section 9.5). Without the setting nothing changes. |
| `JsonLists` | object: URL prefix → `{ "items": "…", "title": "…", "link": "…", "text": "…", "date": "…", "image": "…", "author": "…", "id": "…", "categories": "…", "starts": "…", "until": "…", "watch": "…", "maxItems": 2000 }` | none | The JSON answer of any API read as a feed, for the URLs that start with a prefix (the longest matching prefix wins). XFeeder reads the usual names (`title`, `url`, `published_at`, …) by itself; this says where things are when an API calls them something else or puts them deeper. A value is a path: names and numbers with dots between them (`mission.description`, `images.0.url`, `-1` for the last of a list), a name on a list for each of its members (`tags.name`), `|` for the first that is there (`url\|story_url`), `/` in front of what stands next to the list (`/currency`). With `{…}` in it, it is a text with paths in it: `"title": "{title}, {price.final}"`. A list of values is read until one says something. `items` is the path of the list (without it the answer itself, or the one entry it is); in an object of entries `{@key}` is the name of each. Only `title` is required. In `text`, which may have HTML, a line (up to `<br>`) without anything in its places is left out; an address with a part missing is none. `id` says what makes an entry a new one (else its link does). `watch` is something in it that changes, a price, a state, a date: when it is not what it was at the last check, the entry comes again and says what it was ("**Before:** 100 zł"). `starts` and `until` are shown as "🗓️ When", in the reader's own time. An empty list is an answer; one that is not there gives a warning. XFeeder knows some APIs, whose address is enough. Those and ready examples: [json-lists.md](json-lists.md) |
| `FindFeeds` | `true` / `false` | `true` | A web page in `RSS` leads to its feed. The feed is remembered (in the feed store) and read alone, with its own `ETag`/`Last-Modified`; the page is asked again once a day, or when the feed is gone. A page that names no feed and shows no entries is searched for one (see *A site's page* in the table of sources); the log says what was found, the dashboard shows it on the feed's page. Not searched: pages with their own parser, with `HtmlLists` or `HtmlFallback`. `false` = the page is downloaded at every check and only a feed named in its `<head>` is read, as before (YouTube's `@name` pages: once per start). A second check of 100 front pages: 200 answers and 53.9 MB before, 100 answers (72 of them 304) and 3.9 MB now. |
| `PageLists` | `true` / `false` | `true` | A page that names no feed (and led to none before) but says for search engines what it shows is read by that: the price of a product, a list of ads, flats, goods, events ([prices.md](prices.md)). Before the search of `FindFeeds`, but for the front page of a site and a blog, where the search goes first. Two ads with one title are two (`MovedEntries` leaves them alone), and one that comes in at the end of a long list counts as seen: it moved up from the next page. A page that says nothing and has no feed is read by its links ([pages.md](pages.md)). `false` = such pages give nothing, as before. |
| `HtmlFallback` | `true` / list of texts | off | A web page with no feed (and none it advertises) becomes one entry: its title, description and image. `true` = any such page, a list = only URLs containing one of the texts. Off by default, so a login wall, a parked domain or an error page answered with 200 is not posted. |
| `SteamPics` | object | none | Settings of the `steampics://` sources, see [below](#settingssteampics). |
| `FirstRunSend`          | number ≥ 0       | `0`       | The default `FirstRunSend` for channels (see [2.2](#22-channel-settings)). `0` = for a new feed send nothing, only remember the current entries. |
| `Diagnostics`           | `true` or object | off       | The diagnostics recorder, see below. **Needs a restart.** |

### `Settings.Diagnostics`

Writes every event and every log line (without tokens and webhook URLs) to
`diagnostics/events-YYYY-MM-DD.txt`, and every few minutes creates the report
`diagnostics/summary-YYYY-MM-DD.md`. The report shows the delay from publication to
Discord, the slowest feeds and hints on what to speed up.

| Setting          | Default         | What it does |
|------------------|-----------------|--------------|
| `Enabled`        | `true`          | Turns the recorder on (when the section exists). |
| `Dir`            | `diagnostics`   | Folder for the files (relative = next to `config.json`). |
| `SummaryMinutes` | `15`            | How often to refresh the report, in minutes (1–1440). |
| `RetentionDays`  | `14`            | How many days to keep the files (1–365). Older ones are deleted. |
| `MaxFileMB`      | `256`           | Maximum size of the event file per day. Beyond it, events are only counted in the report. `0` = no limit (files older than `RetentionDays` are still removed). |

```json
"Settings": {
  "Logs": false,
  "MaxConcurrentChannels": 2,
  "FirstRunSend": 1,
  "Diagnostics": { "Enabled": true, "RetentionDays": 30, "MaxFileMB": 512, "SummaryMinutes": 15 }
}
```

Shorter: `"Diagnostics": true` (all defaults). In production with 10 channels it takes
about 3 MB a day.

### `Settings.SteamPics`

Settings of the `steampics://` sources: builds, branches and changes of Steam games. XFeeder
asks Steam itself, signed in anonymously, the way SteamDB does: over HTTPS (through the `Proxy`,
if there is one), without another program or an account. All games of the config take one
question and about a second.

| Setting          | Default         | What it does |
|------------------|-----------------|--------------|
| `Direct` | see right | `true`: Steam itself is asked. `false`: only [SteamCMD](https://developer.valvesoftware.com/wiki/SteamCMD) is, as in older versions. Without the setting: SteamCMD where it is installed (or `Command` names it), Steam itself where it is not or when SteamCMD fails. Both show the same, so switching posts nothing. |
| `Live` | `false` | `true`: XFeeder stays connected and asks Steam every ~10 s what changed. A new build is posted some seconds after Steam has it, and Steam is asked only about the games that changed. When the connection breaks it is made again and goes on where it was: Steam remembers the changes of three to four hours, after a longer break every game is asked about. Turning it on or off works without a restart. With SteamCMD a change starts a run at once. |
| `LiveMinSeconds` | `0`, with SteamCMD `120` | The least time between two of live mode's checks; changes in between come with the next one. |
| `MinIntervalMinutes` | `10` | Without live mode: how often Steam is asked, at most. |
| `IgnoreBranches` | `^dprp?$` | Branches that are not posted (regex). The default are Valve's internal ones; `""` = none. |
| `Changelists` | `false` | `true` also posts every change number that has no new build or branch, with the names of what changed (category `Changelist`). |
| `Details` | `false` | `true` says in the post what else changed, in words, as SteamDB's History page does: `Reviews: 86% → 85%`, `Systems: Windows → Windows, macOS`, `Steam Deck: Playable → Verified`, `Languages added: Polish`, `Pictures: header, logo`. In a new build's post, or with `Changelists` in a post of its own, in place of Steam's names (`review_percentage`). |
| `Tokens` | none | Access tokens of games that Steam hides, `{ "1422450": "…" }`; see below. |
| `RawLog` | `true` | Every change of a game, noise included, goes to `steam_pics.changes.jsonl` next to `cache.json`; before it passes 20 MB it is put aside as `….jsonl.1`. |
| `Command` | `/usr/games/steamcmd` if it exists, else `steamcmd` | SteamCMD. |
| `TimeoutSeconds` | `180` | How long a SteamCMD run may take; the first of the day updates SteamCMD itself. |
| `Login`, `Password` | none | Only with SteamCMD: a Steam account instead of anonymous, see below. |

The state lives in `steam_pics.json`. A game that no channel has had for 30 days is taken out of it.

**Games that Steam hides.** Of some games an anonymous asker sees neither builds nor branches
(Deadlock, Risk of Rain 2); the log names them. There are two ways.

*With the game's access token* no account is needed where XFeeder runs. It is a number that Steam
gives to the owners of a game, the same to all of them, and it says nothing about who asks; SteamDB
gets it from people who run its [token dumper](https://github.com/SteamDatabase/SteamTokenDumper).
Your Steam client has written it down. Run this where Steam is installed (on the Deck, too), and
put the line that it prints into `Settings`:

```bash
xfeeder steam-tokens 1422450 632360
# "SteamPics": { "Direct": true, "Tokens": { "1422450": "…", "632360": "…" } }
```

Without numbers it looks for the `steampics://` games of `config.json`; `--steam DIR` names Steam's
folder where it is not found. The command only reads files of the client and asks nobody. Steam
gives a game a new token now and then: then a warning in the log says that the old one is no longer
taken, and the command prints the new one.

*With an account that owns the game* SteamCMD can ask (`"Direct": false`, or without `Direct`):
`"Login": "${STEAMCMD_LOGIN}"` and `"Password": "${STEAMCMD_PASSWORD}"`, with both in `.env`. Runs
use SteamCMD's saved session; only when there is none (first run, expired) the password is used, from
a 0600 temporary script, never on the command line or in logs. Steam may then ask to approve the
login in the Steam Mobile app: the log says so. SteamCMD itself waits only about a minute (`ERROR
(Timeout)` after ~68 s, seen 2026-11-26), so approve it right away. If the login fails (wrong
password, not approved in time, a code by e-mail), a warning is logged and anonymous is used for 6
hours, also across restarts, so Steam is not asked again and again; a network error or rate limit
never sends the password. The dashboard never shows or changes `STEAMCMD_PASSWORD`. Without
`Password`, log in once by hand (`steamcmd +login NAME`). A separate Steam account for the bot is
safer than your own.

A game read for the first time in another way is compared from then on, so switching posts nothing.

## 5. `Telegram`

The `Telegram` section in the main config holds the shared settings. A channel can complete
or override them with its own `Telegram` object.

> **Note:** if the main section has `BotToken` and `ChatID`, **every channel** also posts to
> Telegram. To keep a channel from doing so, give it `"Telegram": { "Enabled": false }`.

| Setting                 | Type             | Default   | What it does |
|-------------------------|------------------|-----------|--------------|
| `Enabled`               | `true` / `false` | `true`    | Turns Telegram on. |
| `BotToken`              | text             | –         | The bot token from @BotFather. **Required.** |
| `ApiUrl`                | URL              | `https://api.telegram.org` | Another address of the Bot API: a [server of your own](https://github.com/tdlib/telegram-bot-api), or a relay where `api.telegram.org` is blocked. It gets the bot token with every request, so only one you trust. |
| `ChatID`                | text / number    | –         | Chat ID (`-100…` for groups and channels) or `@channel_name`. **Required.** |
| `MessageThreadID`       | number / `null`  | –         | Topic (thread) ID in a group with topics. |
| `DisableWebPagePreview` | `true` / `false` | `false`   | Turns off the link preview under the message. |
| `SendPhoto`             | `true` / `false` | `true`    | An entry with an image is sent as a photo with a caption (up to 1024 characters). When Telegram rejects the image, a plain message is sent. |
| `TimeoutMs`             | number (ms)      | `60000`   | How long one request to Telegram waits for its answer. Telegram fetches a picture before it answers; giving up earlier can leave a post nobody confirmed (`Settings.RetryUnconfirmed`). |
| `LongPosts`             | `true` / `false` | `false`   | Telegram gets the post text Discord shows (`contentText`, up to about 4000 characters, from `Settings.PostText` sources and `FullText`) with links, bold, code and quotes, instead of the short plain text (at most 2600 characters), in as many messages as it takes, about one a second. A `Template.Telegram` of the channel goes first. Only when that text is longer than what the usual message shows (the title and the snippet): a shorter post stays one usual message, with its photo. The first message previews the article (`link`), not the first link in the text (`DisableWebPagePreview` turns previews off). The entry counts as sent with the first message; a later part that fails is logged, not sent again. A long post goes as text, without `SendPhoto`. |
| `MediaGroups`           | `true` / `false` | `false`   | An entry with several pictures (the ones the Discord gallery shows: the other images of a Bluesky post, a Discord message's image attachments; at most 10) goes as one album, the text being the caption of the first picture. Only when the text fits a caption (1024 characters), else the usual message; needs `SendPhoto`. When Telegram refuses a picture of the album, the usual one-photo message is sent instead. |

An empty `BotToken` or `ChatID` in a channel (`""`) means "use the value from the main
section".

```json
"Telegram": {
  "BotToken": "${TELEGRAM_BOT_TOKEN}",
  "ChatID": "${TELEGRAM_CHAT_ID}"
},
"channels2": {
  "dev": {
    "Webhook": "${DISCORD_WEBHOOK_DEV}",
    "Telegram": { "ChatID": "${TELEGRAM_CHAT_ID_DEV}", "MessageThreadID": 12 },
    "RSS": ["https://github.com/user/repo/commits/main.atom"]
  },
  "discordOnly": {
    "Webhook": "${DISCORD_WEBHOOK_MAIN}",
    "Telegram": { "Enabled": false },
    "RSS": ["https://example.com/feed"]
  }
}
```

## 6. `Auth` and a Discord channel as a source

A channel can read messages from a Discord channel (instead of a feed) and pass them on to a
webhook or Telegram. Reading needs a Discord **user account token**.

> Using a user account token from a program is against Discord's Terms of Service and can
> get the account banned. Use at your own risk.

`Auth` holds the shared login data for all source channels:

| Setting              | What it does |
|----------------------|--------------|
| `Token`              | The user account token. Required (here or in the channel's `Discord.Token`). |
| `x-super-properties` | Discord's browser header (optional; looks more like an ordinary client). |
| `cookie`             | Browser cookies (optional). |
| `GitHubToken`        | Token for the GitHub API, see [6.1](#61-the-github-api-as-a-source-authgithubtoken). |

The `Discord` object in a channel:

| Setting                         | Default   | What it does |
|---------------------------------|-----------|--------------|
| `ChannelIDs` (list) or `ChannelID` | –      | The Discord channels to read. **Required.** This is not the server ID. |
| `GuildID`                       | –         | The server ID (for links to messages). |
| `Limit`                         | `50`      | How many recent messages to fetch from each channel. |
| `Timeout`                       | `15000`   | Request timeout (ms). |
| `Webhook`, `Thread`             | from the channel | A different destination just for messages from Discord. |
| `Token`, `cookie`, `x-super-properties` | from `Auth` | Override the login data for this channel. |

```json
"Auth": { "Token": "${DISCORD_AUTH_TOKEN}" },
"channels3": {
  "announcements": {
    "Webhook": "${DISCORD_WEBHOOK_MAIN}",
    "Discord": { "GuildID": "1008460463148900373", "ChannelIDs": ["1405113384818708500"], "Limit": 20 }
  }
}
```

### 6.1 The GitHub API as a source (`Auth.GitHubToken`)

The Atom feeds on github.com give the commits of one branch (and they are current), but the
account activity feed (`github.com/LOGIN.atom`) takes its data from GitHub's "events", which
can be **several days behind**. The GitHub API gives, without delay, what the feeds lack. You
write the API URL like any feed:

| URL | What it posts |
|-----|---------------|
| `https://api.github.com/repos/OWNER/REPO/commits?sha=BRANCH` | commits (also from private repos) |
| `https://api.github.com/repos/OWNER/REPO/issues?state=all&sort=created` | issues and pull requests |
| `https://api.github.com/user/issues?filter=all&state=all&sort=created` | issues and PRs from all your repos (needs a token) |
| `https://api.github.com/repos/OWNER/REPO/pulls?state=all&sort=created&direction=desc` | pull requests only |
| `https://api.github.com/repos/OWNER/REPO/releases` | releases (drafts skipped) |
| `https://api.github.com/repos/OWNER/REPO/branches` | new branches |
| `https://api.github.com/repos/OWNER/REPO/tags` | new tags |
| `https://api.github.com/repos/OWNER/REPO/comments` | comments on commits, the newest (two requests a check). [SteamDB's trackers](https://github.com/SteamTracking) have one for each new build of CS2, Dota 2 and Deadlock, written by an AI: all that changed in the game's files, in plain words. The first sentence is the post's title. `https://api.github.com/repos/SteamTracking/GameTracking-CS2/comments`, `…/GameTracking-Dota2/…`, `…/GameTracking-Deadlock/…` |
| `https://api.github.com/repos/OWNER/REPO/events?per_page=100` | what happened in a repository, in one feed: comments on commits, new issues, releases, tags, branches, wiki pages; no pushes, stars or forks. GitHub adds events with a delay of up to some hours |

What people wrote in Markdown looks in the post as on GitHub: headings, lists, tables, pictures,
`#123` as a link.

```json
"Auth": { "GitHubToken": "${GITHUB_TOKEN}" }
```

The token (in `.env`: `GITHUB_TOKEN=...`) is sent **only** to api.github.com. It gives a limit
of 5000 requests per hour instead of 60 and access to private repos. XFeeder only reads
(GET), so a fine-grained token with *Read-only* permissions (Contents, Issues, Pull
requests, Metadata) is enough. With a token, unchanged answers (HTTP 304) do not use up the
limit; without one they do. The token is masked in logs. Without a token, public repos also
work, within 60 requests/h: 13 API URLs checked every 30 minutes already use 26 of them.
When the limit is used up (or GitHub asks to slow down), XFeeder sends no API request until
GitHub's reset time, for every API URL at once, and logs the warning once per hour.

Do not add API commits for a branch that already has an Atom commit feed in the same
channel: history is kept per feed URL, so the same commit would be posted twice.

## 7. `Proxy`

| Setting   | Default   | What it does |
|-----------|-----------|--------------|
| `Enabled` | `false`   | Routes XFeeder's HTTP requests through a proxy: feeds, posts to Discord, Telegram and the webhooks. |
| `Url`     | –         | HTTP proxy address: `http://host:port` or `https://host:port`, also with `user:password@`. SOCKS is not supported. Services on the same machine (`localhost`, `127.0.0.0/8`, `::1`) are asked directly. |
| `Content` | `false`   | Addresses that come from feed content are asked directly, from this machine: article pages (`FullText`, `OgImage`), image checks and the feed that a page names. That way the address that was checked to be public is the one that gets asked. `true` sends them through the proxy too, for a machine that must not show its own address or whose address the sites refuse. The proxy looks the names up itself, so XFeeder first looks each one up here, redirects too, and asks only for public ones; the machine needs a working DNS. A name can point elsewhere by the time the proxy looks it up, so give this only to a proxy that does not let others into its own network. |

```json
"Proxy": { "Enabled": true, "Url": "http://127.0.0.1:8080", "Content": true }
```

The Scrapling browser has its own setting: `proxy` in the Scrapling options.

## 8. `network`: limits and timeouts

The section is optional and the defaults suit a server. An unknown key or an out-of-range
value is a config **error**, reported by `--check-config`.

| Setting | Default | Range | What it does |
|---------|---------|-------|--------------|
| `bandwidthProfile` | `unlimited` | `potato`, `low`, `medium`, `high`, `very-high`, `unlimited`, `custom` | Download limit: potato 10 kbit/s, low 2 Mbit/s, medium 10, high 50, very-high 100 Mbit/s. |
| `downloadLimitMbps` | – | > 0 | Download limit in Mbit/s. Only with `custom`. |
| `uploadLimitMbps` | – | > 0 | Upload limit in Mbit/s. Only with `custom`. |
| `networkFriendlyMode` | `false` | – | Frugal mode: by default at most 2 HTTP requests and 1 browser at a time. |
| `maxConcurrentRequests` | no limit | 1–10000 | How many HTTP requests at once. |
| `maxConcurrentScraplingRequests` | no limit | 1–10000 | How many browser fetches at once. |
| `scraplingResourceSaving` | `true` | – | The browser does not load images or fonts (does not apply to solving Cloudflare). |
| `setupTimeoutMs` | `15000` | 0–… | Connection setup timeout. |
| `idleTimeoutMs` | `15000` | 0–… | How long silence may last during a download. |
| `requestDeadlineMs` | 120000 | 1–… | A hard time limit for a whole request, retries included. |
| `shutdownGraceMs` | `5000` | 0–60000 | How much time running tasks get when shutting down. |
| `outboundPolicy` | `unrestricted` | `unrestricted`, `public-only` | `public-only` blocks private and local addresses (e.g. `127.0.0.1`, `192.168.…`) and disables Scrapling; redirects are followed only to public addresses (at most 10). Whatever is set here, addresses that come from feed content (a feed a page advertises, article pages, image checks) are always public-only, without the browser. |
| `maxResponseBytes` | 16777216 (16 MiB) | 1–268435456 | Maximum response size after decompression. |
| `maxFeedEntries` | `10000` | 0–10000000 | How many entries of a feed are read; of a longer one the first and the last 5,000. An answer with more than a hundred times as many elements or values is not read at all. It keeps a broken or a hostile site from filling the memory. `0`: no limit. |

```json
"network": { "networkFriendlyMode": true, "requestDeadlineMs": 60000 }
```

## 9. `Scrapling`: a browser for sites that block bots

Some sites (e.g. behind Cloudflare) reject ordinary requests. Scrapling fetches them with a
real browser (Chromium). It **needs** Python and Scrapling installed in `scrapling/.venv`
(instructions in [`scrapling/README.md`](../scrapling/README.md)). The browser is much
slower (10–30 s per page instead of a fraction of a second) and uses a few hundred MB of RAM,
so use it only where it is necessary.

### 9.1 When XFeeder uses the browser

| Setting | Effect |
|---------|--------|
| `Enabled: false` | Never. |
| `PerUrlConfig["url"].enabled: true` | Always for this URL. |
| `PerUrlConfig["url"].fallback: true` | For this URL a plain request first; the browser only when the site blocks. **Recommended.** |
| `AutoFallback: true` | Like `fallback`, but for **all** feeds. |
| `ForceGlobal: true` | Always for all feeds (very slow). |
| `PerUrlConfig["url"].enabled: false` | Never for this URL, despite the global settings. |

"The site blocked" means a code from `FallbackStatusCodes` (default 403, 429, 503) or a
detected anti-bot page (see `AntiBot`).

A production example: boop.pl always blocks, while gry-wideo.pl works without the browser
(0.3 s instead of 10.5 s) but keeps the browser in reserve:

```json
"Scrapling": {
  "Enabled": true,
  "AutoFallback": false,
  "PerUrlConfig": {
    "https://boop.pl/rss": { "enabled": true, "mode": "stealthy-fetch" },
    "https://gry-wideo.pl/rss": { "fallback": true, "mode": "stealthy-fetch", "wait": 8000, "networkIdle": true }
  }
}
```

### 9.2 Main settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `Enabled` | `true` | Turns Scrapling on (works only when installed in `scrapling/.venv`). |
| `AutoFallback` | `true` | The browser for every blocked feed. |
| `ForceGlobal` | `false` | The browser for every feed. |
| `FallbackStatusCodes` | `[403, 429, 503]` | HTTP codes that mean a block. |
| `ReuseClearance` | `false` | **Temporary, can be turned off.** After the browser passes Cloudflare, keeps the site's cookies (`cf_clearance`) and the browser's User-Agent in `clearance.json` (next to `config.json`, mode 0600, not committed to git). Later checks of that site go through plain HTTP with that cookie first (boop.pl: 8–11 ms instead of 26 s). When the site rejects it, the entry is dropped and the browser works as before. `false` or absent = the previous system; `clearance.json` can then be deleted. |
| `AntiBot` | – | Recognising anti-bot pages, see 9.4. |
| `DefaultOptions` | – | Fetch options for all URLs, see 9.3. |
| `PerUrlConfig` | – | Settings for specific URLs (the URL must be **identical** to the one in the channel). The same options as `DefaultOptions` plus `enabled`, `fallback`, `antiBot`, `htmlParseOptions`. |

### 9.3 Fetch options (`DefaultOptions` and `PerUrlConfig`)

Modes (`mode`):

| Mode | What it does | Speed |
|------|--------------|-------|
| `get` | An HTTP request pretending to be a browser, without starting a browser. | fast |
| `fetch` | A browser. | slow |
| `stealthy-fetch` | A browser that hides automation; solves Cloudflare by default. | slowest, most effective |

If a mode fails, the next ones from `AntiBot.ModeOrder` are tried (at most `MaxAttempts`).

The main browser options (`fetch`, `stealthy-fetch`):

| Option | Default | What it does |
|--------|---------|--------------|
| `solveCloudflare` | `true` in `stealthy-fetch` | Solves the Cloudflare challenge (Turnstile). Raises the timeout to at least 60 s. |
| `timeoutMs` | `30000` | Page load timeout. |
| `wait` | `0` | How many ms to wait after loading (e.g. `8000` when the content appears late). |
| `networkIdle` | `false` | Wait until the page stops loading data. |
| `waitSelector` | – | Wait for a CSS element, e.g. `".content-ready"`. |
| `headless` | `true` | A browser without a window. |
| `disableResources` | depends on `scraplingResourceSaving` | Do not load images, fonts and similar resources (faster, but may break Cloudflare). |
| `blockAds` | `false` | Block ads. |
| `blockWebrtc`, `hideCanvas`, `allowWebgl` | – | Extra hiding of the browser fingerprint. |
| `realChrome` | `false` | Use the installed Chrome instead of Chromium. |
| `locale` | – | Browser language, e.g. `"pl-PL"`. |
| `proxy` | – | A proxy for the browser. |
| `extraHeaders` | – | Extra headers, e.g. `{"Accept-Language": "pl"}`. |
| `cookies` | – | Starting cookies. |
| `dnsOverHttps` | `false` | DNS over HTTPS. |
| `maxPages` | – | How many tabs a browser session can have. |

`get` mode options: `headers`, `timeoutSeconds` (default 30), `followRedirects` (`true`),
`verify` (`true`), `impersonate` (e.g. `"chrome"`), `stealthyHeaders` (`true`), `proxy`.

### 9.4 `AntiBot`: recognising blocking pages

Can be set globally (`Scrapling.AntiBot`) or per URL (`PerUrlConfig[…].antiBot`).

| Setting | Default | What it does |
|---------|---------|--------------|
| `Enabled` | `true` | Anti-bot page detection. |
| `StatusCodes` | `[403, 429, 503]` | Codes treated as a block. |
| `HeaderKeys` | – | Headers that give the protection away (e.g. `cf-mitigated`). |
| `BodySignatures` / `TitleSignatures` | – | Texts in the body / title of a challenge page (e.g. "just a moment"). |
| `TreatCloudflareAsSignal` | `true` | An answer from a Cloudflare server counts as a block signal. |
| `MinBodyBytes` | `0` | A suspiciously small answer (with other signals) = a block. |
| `MinConfidence` | `40` | Confidence threshold (0–100) from which a page counts as a block. |
| `PreferStealthOnSignals` | `true` | When a block is detected, start with `stealthy-fetch`. |
| `ModeOrder` | `["get", "fetch", "stealthy-fetch"]` | Order of modes for successive attempts. |
| `MaxAttempts` | `3` | At most how many modes to try. |
| `LogDecisions` | `false` | Write to the log why a page was treated as blocked. |

### 9.5 `htmlParseOptions`: a page without a feed

When the browser returns an ordinary HTML page, entries are cut out of it with CSS
selectors:

| Option | Default |
|--------|---------|
| `itemSelector` | `article, .post, .entry, li` |
| `titleSelector` | `h1, h2, h3, .title, .entry-title` |
| `linkSelector` | `a[href]` |
| `dateSelector` | `time[datetime], time, .date, .published` |
| `authorSelector` | `.author, [rel='author']` |

```json
"PerUrlConfig": {
  "https://example.com/news": {
    "enabled": true,
    "mode": "fetch",
    "htmlParseOptions": { "itemSelector": ".news-item", "titleSelector": "h3", "linkSelector": "a.more" }
  }
}
```

## 10. `Solver`: FlareSolverr / Byparr

An alternative to Scrapling: an external service with the FlareSolverr API (FlareSolverr,
Byparr, TRAWL), run separately (usually in Docker).

| Setting | Default | What it does |
|---------|---------|--------------|
| `Enabled` | `true` (when the section exists) | Turns the solver on. |
| `Url` | – | The service address, e.g. `http://127.0.0.1:8191`. **Required.** |
| `Feeds` | – | Feeds always fetched through the solver. |
| `Auto` | `false` | Other feeds go through the solver when a plain request is blocked. |
| `OnStatus` | `[403, 503]` | HTTP codes that trigger `Auto`. |
| `MaxTimeoutMs` | `60000` | How long the solver may work on one page. |

```json
"Solver": { "Url": "http://127.0.0.1:8191", "Feeds": ["https://boop.pl/rss"], "Auto": false }
```

## 11. Commands and environment variables

```
xfeeder [run] [--dry-run] [--once] [--check-config] [--debug-expert]
              [--config PATH] [--cache PATH]
xfeeder dashboard [--data-dir FOLDER]
xfeeder health [--config PATH]
xfeeder preview <URL>... [--profile NAME] [--items N] [--pages] [--bench N] [--json]
xfeeder preview --channel NAME [URL]... [--saved] [--items N]
xfeeder rerender [--channel NAME] [--hours N] [--limit N] [--apply]
xfeeder steam-tokens [APPID]... [--steam DIR]
xfeeder --version | --help
```

| Option | What it does |
|--------|--------------|
| `--check-config` | Loads and checks the config, prints the number of channels and every problem the dashboard would show (sections that are not executed, settings that do nothing), exits. |
| `--dry-run` | Fetches everything and shows what it would send; sends and saves nothing. |
| `--once` | One round of all channels, `Settings.MaxConcurrentChannels` at a time, then exit. **Really sends**, unless combined with `--dry-run`. |
| `--debug-expert` | Detailed technical events in the log (secrets hidden). |
| `--config`, `--cache` | Another location of `config.json` and `cache.json` (default: the current folder). |
| `preview <URL>` | Shows what XFeeder reads from a feed (title, author, date, image, link, text) and how long the download, parsing and image check take. Sends and saves nothing; uses Scrapling, the solver and the proxy from `config.json`. It also says when `FullText` or `OgImage` would make the posts of this feed fuller; `--pages` shows the entries with both. `--bench 10` measures 10 times (min/median/p95/max), `--profile news` checks all feeds of a profile, `--json` gives output for scripts. |
| `preview --channel NAME` | Which entries of the channel's feeds its [`Filters`](#23-filters-filtering-entries) let through, what holds back the others, and what its [`Replace`](#26-replace-what-a-site-writes-into-every-post) takes out. With addresses: of these instead; with `--saved`: of the entries that the worker has saved, without asking anybody. With `--json --payload`: the posts that the channel makes of them, as Discord gets them. |
| `rerender` | Rebuilds Discord posts already sent in the current layout, by editing the messages through their webhook (sends nothing new). Uses `sent.json` (next to `cache.json`, written since this version: message ID and entry content, no webhook URLs), so older posts stay as they are, and so do posts of Discord messages (the addresses of their pictures expire). Without `--apply` it only lists what it would change. `--channel channels11#11` limits it to a channel, `--hours 24` to the last hours, `--limit` (50) to the newest posts. |
| `steam-tokens` | Prints the access tokens of games that Steam hides, from the files of the Steam client on this machine, for [`Settings.SteamPics.Tokens`](#settingssteampics). |
| `health` | Says in a line whether the worker of this `config.json` gets on: `ok: …` and exit code 0, or what is wrong and 1 (no worker, silent for a minute, state that cannot be saved, checks in which nothing happens). For Docker (the images ask it once a minute), a monitor or a script. |
| `dashboard --data-dir` | Starts the web dashboard for a folder with `config.json`. Default `http://127.0.0.1:3000`. English or Polish: the EN · PL switch in the top right corner (remembered in a cookie). It controls only a worker it started itself; a systemd worker is handled with `systemctl`. All pages: [dashboard guide](dashboard.md). |

```sh
XFEEDER_DASHBOARD_PASSWORD='a-strong-password' ./xfeeder dashboard --data-dir /opt/xfeeder
```

Variables can be set in the system or in `.env`.

| Variable | What it does |
|----------|--------------|
| `XFEEDER_DRY_RUN=1` | Fetches everything but sends and saves nothing (a test). |
| `XFEEDER_RUN_ONCE=1` | One round of all channels, then exit. |
| `XFEEDER_DEBUG_EXPERT=1` | Like `Settings.DebugExpert`. |
| `XFEEDER_THREADS=1` | One thread for the work instead of two (up to 16): 3 MB less memory with 278 feeds, the same CPU. While one large page is read, the others wait for it, and a start with many feeds takes longer. |
| `XFEEDER_DIAGNOSTICS=1` | Turns diagnostics on (like `Settings.Diagnostics: true`). |
| `XFEEDER_DASHBOARD_PASSWORD` | Dashboard password. **Required** when the dashboard listens beyond `127.0.0.1`. |
| `XFEEDER_DASHBOARD_HOST` / `_PORT` | Dashboard address and port (default `127.0.0.1:3000`). |
| `XFEEDER_DASHBOARD_PUBLIC_ORIGIN` | The dashboard's public address behind a reverse proxy, e.g. `https://feeds.example.com`. |
| `XFEEDER_DASHBOARD_BASE_PATH` | The path of that address below which the dashboard is, e.g. `/xfeeder/dashboard`. See [dashboard.md](dashboard.md#below-a-path-of-a-site). |
| `XFEEDER_DASHBOARD_WORKER_CONTROL` | `off` = no Start/Stop/Restart in the dashboard (the worker runs as its own service or container). See [dashboard.md](dashboard.md). |
| `XFEEDER_DASHBOARD_SESSION_TTL_HOURS` | How long a login lasts (default 12 h). |
| `XFEEDER_DASHBOARD_LAYOUT` | `classic` = the dashboard with nothing but the pages of its Developer section, as it was before 3.2. |
| `XFEEDER_SERVICE_UNIT` | systemd unit whose journal the dashboard's Logs page shows (default `xfeeder`). |
| `MALLOC_ARENA_MAX`, `MALLOC_MMAP_THRESHOLD_`, `MALLOC_TRIM_THRESHOLD_` | glibc's own, for a program that was compiled on this system (not for the releases and the images). Without them XFeeder sets 1, 131072 and 131072, so that memory goes back to the system. |
| `XFEEDER_UPDATES` | `off` = no [updates](deployment.md#updating) by XFeeder itself, and the installed program is the one that runs. `docker` (set in the images) = the same, and the dashboard says how a new image is got. |
| `XFEEDER_UPDATE_REPO` | For forks: whose releases and source updates take, `owner/name` on GitHub. Only from the environment of the process, never from `.env`, which the dashboard can write. |

## 12. Checking the config and common problems

Before starting:

```sh
./xfeeder --check-config            # errors and warnings, number of channels
./xfeeder --dry-run --once          # a full round without sending
```

| Message / symptom | Cause and fix |
|-------------------|---------------|
| `missing delivery target` | The channel has neither `Webhook` nor a complete Telegram. Also check that the `${…}` variable exists in `.env`. |
| `missing feed sources or Discord source` | The channel has no `RSS`/`Feeds`/… and no `Discord`. |
| `Telegram is enabled but BotToken or ChatID is missing` | Fill in both fields or set `Telegram.Enabled: false`. |
| `cache key collision` | Two channels in a list group are identical. Give one of them an `ID`, or use a named group. |
| `… is there twice; only the last one counts` | Two channels (or settings) have the same name in one place, usually after copying one. JSON keeps the last; the first is not executed. Rename one. |
| `… is read nowhere: did you mean …?` | A typo or another case in the name of a setting (`"webhook"`, `"TimeCheker"`). Names that resemble nothing are left alone: they can be your notes. |
| `… is read nowhere: it belongs in …` | A setting of a channel in `Settings` or next to the groups, or the other way round. |
| `write false without quotes` | `"false"` in quotes is a text, and most switches take it for on. |
| `${…} is not set in .env or the environment` | The value stays empty: a typo in one of the two places, or the line is missing in `.env`. |
| `is not an address` / `not the whole address of a Discord webhook` | `https://` is missing, or the address was not copied to its end. |
| `Invalid JSON in …` | `config.json` cannot be read; the message says where and what to do. A running worker keeps the last config that could be read and says it once. |
| `Unsupported configuration section` | An unknown section (e.g. a typo in the name or the old `Matrix`). Nothing in it is executed. |
| A new channel sent nothing | That is intended: the first check only remembers entries. Set `FirstRunSend` if you want the last few right away. |
| A feed returns 403 | The site blocks bots: add it to `Scrapling.PerUrlConfig` with `"fallback": true`. |
| Entries arrive with a long delay | Mostly `TimeChecker`: an entry waits half an interval on average. The diagnostics report shows which feeds can be checked more often; `Settings.AdaptivePolling` does it automatically. |

Diagnostics (`Settings.Diagnostics`) and its report in `diagnostics/summary-*.md` are the
best place to check which feed is slow or failing.
